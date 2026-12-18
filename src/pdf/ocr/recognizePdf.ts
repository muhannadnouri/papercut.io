import { MYNA_OCR_MODEL_REVISION } from './mynaOcr'
import { pdfTextVisibility } from './pdfTextVisibility'
import {
  finalizeUploadedPdf,
  getUploadedPdfAssetUrl,
  getUploadedPdfPageText,
  storeUploadedPdfPageText,
  type PdfPageTextLayer,
  type UploadedDocument,
} from '../../uploads/DocumentUploads'
import {
  loadPdfJs,
  pdfJsAssetRoot,
} from '../pdfJs'
import { pageTextLayer } from '../pdfImport'
import {
  finalizedPdfTextStatus,
  hasPdfPageImages,
  hasUsableNativePdfText,
} from './pdfOcrReadiness'
import {
  pdfOcrEngineOf,
  throwIfPdfOcrAborted,
  type PdfOcrEngine,
} from './pdfOcrEngine'
import {
  createTesseractPdfOcrEngine,
  type PdfOcrLanguage,
} from './tesseractOcr'

export { pdfOcrRenderScale } from './tesseractOcr'

const LOW_OCR_CONFIDENCE = 0.5

export const PDF_OCR_NO_TEXT = 'pdf-ocr-no-text'

export interface PdfRecognitionProgress {
  phase: 'preparing' | 'recognizing' | 'indexing'
  pageNumber: number
  pageCount: number
}

export interface PdfRecognitionIssues {
  failedPages: number[]
  unrecognizedPages: number[]
  lowConfidencePages: number[]
}

export interface PdfRecognitionResult {
  document: UploadedDocument
  issues: PdfRecognitionIssues
}

export class PdfRecognitionNoTextError extends Error {
  readonly issues: PdfRecognitionIssues

  constructor(issues: PdfRecognitionIssues) {
    super(PDF_OCR_NO_TEXT)
    this.name = 'PdfRecognitionNoTextError'
    this.issues = issues
  }
}

interface PdfRecognitionOptions {
  signal?: AbortSignal
  onProgress?: (progress: PdfRecognitionProgress) => void
  improveIssues?: PdfRecognitionIssues
  engine?: PdfOcrEngine
}

/** Run one engine through the shared PDF page budget, storage and finalization.
 * The default fills image-only pages. An explicit region-aware engine can also
 * reconcile missing image text against an existing native layer. */
export async function recognizePdfDocument(
  document: UploadedDocument,
  language: PdfOcrLanguage,
  options: PdfRecognitionOptions = {},
): Promise<PdfRecognitionResult> {
  if (document.sourceKind !== 'pdf' ||
      (document.textStatus !== 'recognition-required' &&
        document.textStatus !== 'recognition-available' &&
        !(options.engine?.id === 'myna' && document.textStatus === 'ready'))) {
    throw new Error('Document does not support PDF text recognition')
  }

  throwIfPdfOcrAborted(options.signal)
  options.onProgress?.({
    phase: 'preparing',
    pageNumber: 0,
    pageCount: document.sections,
  })
  const [pdfjs, sourceUrl] = await Promise.all([
    loadPdfJs(),
    getUploadedPdfAssetUrl(document.url),
  ])
  const assetRoot = pdfJsAssetRoot()
  const loadingTask = pdfjs.getDocument({
    url: sourceUrl,
    disableStream: true,
    rangeChunkSize: 1_048_576,
    standardFontDataUrl: `${assetRoot}standard_fonts/`,
    wasmUrl: `${assetRoot}wasm/`,
  })
  const improvePages = new Set([
    ...(options.improveIssues?.unrecognizedPages ?? []),
    ...(options.improveIssues?.lowConfidencePages ?? []),
  ])
  const engine = options.engine ?? createTesseractPdfOcrEngine(language, improvePages.size > 0)
  const cancel = () => {
    void loadingTask.destroy().catch(() => undefined)
    void engine.close().catch(() => undefined)
  }
  options.signal?.addEventListener('abort', cancel, { once: true })

  try {
    const pdf = await loadingTask.promise
    throwIfPdfOcrAborted(options.signal)
    let recognizedCharacters = 0
    let hasUsableText = false
    const issues: PdfRecognitionIssues = {
      failedPages: [],
      unrecognizedPages: [],
      lowConfidencePages: [],
    }
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      throwIfPdfOcrAborted(options.signal)
      const page = await pdf.getPage(pageNumber)

      try {
        const content = await page.getTextContent({ disableNormalization: true })
        const nativeUsable = hasUsableNativePdfText(content)
        if (nativeUsable && engine.id === 'tesseract') {
          hasUsableText = true
          continue
        }
        const operatorList = await page.getOperatorList()
        const visibility = engine.id === 'myna' ? pdfTextVisibility(operatorList, pdfjs.OPS) : undefined
        const visibleNative = nativeUsable && visibility !== 'hidden' && visibility !== 'mixed'
        hasUsableText ||= visibleNative
        if (!hasPdfPageImages(operatorList.fnArray, pdfjs.OPS) &&
            !(engine.id === 'myna' && (nativeUsable || visibility === 'hidden' || visibility === 'mixed'))) {
          continue
        }
        throwIfPdfOcrAborted(options.signal)

        const pageIndex = pageNumber - 1
        const existing = await getUploadedPdfPageText(document.url, pageIndex).catch(() => null)
        const existingQuality = existing ? pdfOcrPageQuality(existing) : null
        const priorEngine = existing && pdfOcrEngineOf(existing)
        const improvingPage = improvePages.has(pageNumber)
        const retryTesseract = engine.id === 'tesseract' && priorEngine === 'tesseract' && improvingPage
        // A selected Myna job may replace existing OCR after producing a valid page.
        // During retries, reuse its stored pages and retry the unfinished pages.
        const switchingToMyna = engine.id === 'myna' && existing?.ocr?.modelRevision !== MYNA_OCR_MODEL_REVISION
        if (priorEngine && existingQuality?.characters && !retryTesseract && !switchingToMyna) {
          recognizedCharacters += existingQuality.characters
          if (existingQuality.confidence !== null && existingQuality.confidence < LOW_OCR_CONFIDENCE) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        const viewport = page.getViewport({ scale: 1 })
        const native = visibleNative
          ? pageTextLayer(pdfjs.Util.transform, content, pageIndex, viewport.width, viewport.height, viewport.transform)
          : undefined

        options.onProgress?.({
          phase: 'recognizing',
          pageNumber,
          pageCount: pdf.numPages,
        })
        await engine.start?.()
        throwIfPdfOcrAborted(options.signal)
        try {
          const candidate = await engine.recognize(page, pageIndex, options.signal, native, visibility)
          throwIfPdfOcrAborted(options.signal)
          if (!candidate) {
            if (!visibleNative) {
              issues.unrecognizedPages.push(pageNumber)
            }
            continue
          }
          const layer = retryTesseract && existing && !isPdfOcrPageImprovement(existing, candidate)
            ? existing
            : candidate
          const quality = pdfOcrPageQuality(layer)
          if (quality.characters === 0) {
            issues.unrecognizedPages.push(pageNumber)
            continue
          }
          if (layer === candidate) {
            await storeUploadedPdfPageText(document.url, layer)
          }
          recognizedCharacters += quality.characters
          if (quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE) {
            issues.lowConfidencePages.push(pageNumber)
          }
        } catch (error) {
          throwIfPdfOcrAborted(options.signal)
          console.warn(`Unable to recognize PDF page ${pageNumber}:`, error)
          issues.failedPages.push(pageNumber)
          if (priorEngine && existingQuality && existingQuality.characters > 0) {
            recognizedCharacters += existingQuality.characters
          }
        }
      } finally {
        page.cleanup()
      }
    }

    issues.lowConfidencePages = [...new Set(issues.lowConfidencePages)]
    const hasRecognizedText = hasUsableText || recognizedCharacters > 0
    if (!hasRecognizedText) {
      throw new PdfRecognitionNoTextError(issues)
    }
    options.onProgress?.({
      phase: 'indexing',
      pageNumber: pdf.numPages,
      pageCount: pdf.numPages,
    })
    throwIfPdfOcrAborted(options.signal)
    const updated = await finalizeUploadedPdf(
      document.url,
      document.title,
      pdf.numPages,
      undefined,
      finalizedPdfTextStatus(
        hasRecognizedText,
        issues.failedPages.length > 0 ||
          issues.unrecognizedPages.length > 0 ||
          issues.lowConfidencePages.length > 0,
      ),
    )
    return {
      document: updated,
      issues,
    }
  } finally {
    options.signal?.removeEventListener('abort', cancel)
    await engine.close().catch(() => undefined)
    await loadingTask.destroy().catch(() => undefined)
  }
}

/** Summarize persisted OCR without treating confidence as proof of correctness.
 * Character weighting prevents a short punctuation token from dominating the
 * page score; the conservative threshold asks for review rather than repeating
 * the same deterministic recognition pass. */
export function pdfOcrPageQuality(layer: PdfPageTextLayer): {
  characters: number
  confidence: number | null
} {
  let characters = 0
  let confidenceCharacters = 0
  let weightedConfidence = 0

  for (const block of layer.blocks) {
    const length = block.text.replace(/\s/gu, '').length
    characters += length
    if (block.confidence === null || length === 0) {
      continue
    }
    confidenceCharacters += length
    weightedConfidence += block.confidence * length
  }

  return {
    characters,
    confidence: confidenceCharacters > 0 ? weightedConfidence / confidenceCharacters : null,
  }
}

/** Protect accepted OCR from a weaker second pass: a replacement must improve
 * at least one quality metric without making the other one worse. */
export function isPdfOcrPageImprovement(
  existing: PdfPageTextLayer,
  candidate: PdfPageTextLayer,
): boolean {
  if (existing.ocr || candidate.ocr) {
    return false
  }
  const current = pdfOcrPageQuality(existing)
  const next = pdfOcrPageQuality(candidate)
  const currentConfidence = current.confidence ?? -1
  const nextConfidence = next.confidence ?? -1
  return next.characters >= current.characters &&
    nextConfidence >= currentConfidence &&
    (next.characters > current.characters || nextConfidence > currentConfidence)
}
