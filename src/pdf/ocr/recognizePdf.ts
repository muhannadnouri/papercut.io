import { newPdfRecognitionAttempt } from './pdfRecognitionJob'
import {
  pdfTextVisibility,
  visiblePdfTextContent,
} from './pdfTextVisibility'
import {
  beginUploadedPdfRecognition,
  discardUploadedPdfRecognition,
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
  pdfImageRegions,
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
  attempt?: string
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
        document.textStatus !== 'ready')) {
    throw new Error('Document does not support PDF text recognition')
  }

  throwIfPdfOcrAborted(options.signal)
  options.onProgress?.({
    phase: 'preparing',
    pageNumber: 0,
    pageCount: document.sections,
  })
  const attempt = options.attempt ?? newPdfRecognitionAttempt()
  await beginUploadedPdfRecognition(document.url, attempt)
  const discard = () => discardUploadedPdfRecognition(document.url, attempt).catch(() => undefined)
  const abort = () => {
    void discard()
  }
  options.signal?.addEventListener('abort', abort, { once: true })
  try {
    throwIfPdfOcrAborted(options.signal)
    return await recognizePdfAttempt(document, language, options, attempt)
  } catch (error) {
    await discard()
    throw error
  } finally {
    options.signal?.removeEventListener('abort', abort)
  }
}

async function recognizePdfAttempt(
  document: UploadedDocument,
  language: PdfOcrLanguage,
  options: PdfRecognitionOptions,
  attempt: string,
): Promise<PdfRecognitionResult> {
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
    ...(options.improveIssues?.failedPages ?? []),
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
        const pageIndex = pageNumber - 1
        const existing = await getUploadedPdfPageText(document.url, pageIndex).catch(() => null)
        const existingQuality = existing ? pdfOcrPageQuality(existing) : null
        const priorEngine = existing && pdfOcrEngineOf(existing)
        const isFallback = engine.id === 'tesseract' && (priorEngine === 'myna' || improvePages.has(pageNumber))
        if (engine.id === 'tesseract' && !isFallback && hasUsableNativePdfText(content)) {
          hasUsableText = true
          continue
        }
        const operatorList = await page.getOperatorList()
        const hasImages = hasPdfPageImages(operatorList.fnArray, pdfjs.OPS)
        const inspectPaint = engine.id === 'myna' || isFallback
        let visibility = inspectPaint ? pdfTextVisibility(operatorList, pdfjs.OPS) : undefined
        const mixed = visibility === 'mixed'
        const sourceText = mixed ? visiblePdfTextContent(operatorList, pdfjs.OPS, content) : content
        if (!sourceText) {
          hasUsableText ||= Boolean(existingQuality?.characters)
          issues.lowConfidencePages.push(pageNumber)
          continue
        }
        if (mixed) {
          visibility = 'visible'
        }
        const nativeUsable = visibility !== 'hidden' && (mixed || hasUsableNativePdfText(sourceText))
        hasUsableText ||= nativeUsable
        const viewport = page.getViewport({ scale: 1 })
        const native = nativeUsable
          ? pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, viewport.width, viewport.height, viewport.transform, page)
          : undefined
        if (native && engine.id === 'tesseract') {
          // Tesseract runs whole pages. Keep a previously recovered hybrid page
          // intact when a fallback cannot replace it without losing visible text.
          if (isFallback && hasImages) {
            issues.lowConfidencePages.push(pageNumber)
          } else if (priorEngine === 'myna') {
            await storeUploadedPdfPageText(document.url, native, attempt)
          }
          continue
        }
        if (!hasImages && !(engine.id === 'myna' && (nativeUsable || visibility === 'hidden'))) {
          continue
        }
        throwIfPdfOcrAborted(options.signal)
        const staged = await getUploadedPdfPageText(document.url, pageIndex, attempt).catch(() => null)
        const improvingPage = improvePages.has(pageNumber)
        const retryTesseract = engine.id === 'tesseract' && priorEngine === 'tesseract' && improvingPage
        options.onProgress?.({
          phase: 'recognizing',
          pageNumber,
          pageCount: pdf.numPages,
        })
        await engine.start?.()
        throwIfPdfOcrAborted(options.signal)
        const matchingEngine = (layer: PdfPageTextLayer) => pdfOcrEngineOf(layer) === engine.id &&
          (engine.id !== 'myna' || (engine.layoutVersion !== undefined &&
            layer.ocr?.modelRevision === engine.modelRevision && layer.ocr?.layoutVersion === engine.layoutVersion))
        const reusable = staged && matchingEngine(staged) ? staged
          : existing && matchingEngine(existing) && !improvingPage ? existing : null
        if (reusable) {
          const quality = pdfOcrPageQuality(reusable)
          recognizedCharacters += quality.characters
          if (quality.characters === 0) {
            issues.unrecognizedPages.push(pageNumber)
          }
          if (reusable.ocr?.needsReview || (quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE)) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        try {
          const imageRegions = engine.id === 'myna' && native && visibility === 'visible' && hasImages
            ? pdfImageRegions(operatorList, pdfjs.OPS, pdfjs.Util.transform, viewport) : []
          const candidate = await engine.recognize(page, pageIndex, options.signal, native, visibility, hasImages, imageRegions)
          throwIfPdfOcrAborted(options.signal)
          if (!candidate) {
            if (!nativeUsable) {
              issues.unrecognizedPages.push(pageNumber)
            }
            recognizedCharacters += existingQuality?.characters ?? 0
            continue
          }
          const layer = retryTesseract && existing && !isPdfOcrPageImprovement(existing, candidate)
            ? existing
            : candidate
          const quality = pdfOcrPageQuality(layer)
          if (quality.characters === 0) {
            issues.unrecognizedPages.push(pageNumber)
            // Myna can preserve a source preview when an illustrated page has
            // no extractable text. Never replace an existing searchable layer.
            if (candidate.ocr?.engine === 'myna' && !existingQuality?.characters) {
              await storeUploadedPdfPageText(document.url, candidate, attempt)
            }
            continue
          }
          if (layer === candidate) {
            await storeUploadedPdfPageText(document.url, layer, attempt)
          }
          recognizedCharacters += quality.characters
          if (layer.ocr?.needsReview || (quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE)) {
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
      attempt,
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
