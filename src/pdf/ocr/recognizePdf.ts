import { newPdfRecognitionAttempt } from './pdfRecognitionJob'
import {
  beginUploadedPdfRecognition,
  discardUploadedPdfRecognition,
  finalizeUploadedPdf,
  getUploadedPdfAssetUrl,
  getUploadedPdfPageText,
  storeUploadedPdfPageText,
  type PdfPageTextLayer,
  type PdfReview,
  type UploadedDocument,
} from '../../uploads/DocumentUploads'
import {
  loadPdfJs,
  pdfJsAssetRoot,
} from '../pdfJs'
import {
  inspectPdfPage,
  pageTextLayer,
} from '../pdfImport'
import {
  finalizedPdfTextStatus,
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

export type PdfRecognitionIssues = Omit<PdfReview, 'engine' | 'language'>

export interface PdfRecognitionResult {
  document: UploadedDocument
  issues: PdfRecognitionIssues
  retrySummary?: { updated: number;
    unchanged: number }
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

/**
 * An interrupted attempt may still contain obsolete staged rows. Add a zero-based
 * page index to acceptedPages only after storing or validating it in this run.
 * Review lists use one-based PDF numbers. Retry totals describe committed changes,
 * not accuracy. A newly saved page can still need review.
 */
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
    const acceptedPages: number[] = []
    let recognizedCharacters = 0
    let hasUsableText = false
    const issues: PdfRecognitionIssues = {
      failedPages: [],
      unrecognizedPages: [],
      lowConfidencePages: [],
    }
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      throwIfPdfOcrAborted(options.signal)
      if (improvePages.size && !improvePages.has(pageNumber)) {
        // Finalization retains the committed layer for every untargeted page.
        hasUsableText ||= Boolean((await getUploadedPdfPageText(document.url, pageNumber - 1)).blocks.some(block => block.text.trim()))
        continue
      }
      const pageIndex = pageNumber - 1
      const existing = await getUploadedPdfPageText(document.url, pageIndex)
      const existingQuality = pdfOcrPageQuality(existing)
      const priorEngine = pdfOcrEngineOf(existing)
      const improvingPage = improvePages.has(pageNumber)
      let fatal = false
      async function store(layer: PdfPageTextLayer) {
        fatal = true
        await storeUploadedPdfPageText(document.url, layer, attempt)
        acceptedPages.push(pageIndex)
        fatal = false
      }
      let page
      try {
        page = await pdf.getPage(pageNumber)
        const { content: sourceText, visibility, mixed, hasImages, operatorList } = await inspectPdfPage(page, pdfjs.OPS)
        // Unmappable mixed text needs a raster pass. Never forward the unfiltered layer.
        const nativeUsable = Boolean(sourceText && visibility !== 'hidden' && (mixed || hasUsableNativePdfText(sourceText)))
        hasUsableText ||= nativeUsable
        const viewport = page.getViewport({ scale: 1 })
        const native = nativeUsable && sourceText
          ? pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, viewport.width, viewport.height, viewport.transform, page, mixed)
          : undefined
        if (native && engine.id === 'tesseract' && !improvingPage) {
          if (mixed && !priorEngine && !existing.ocr) {
            await store(native)
          }
          continue
        }
        if (sourceText && !hasImages && engine.id !== 'myna' && !improvingPage) {
          hasUsableText ||= Boolean(existingQuality.characters)
          if (visibility === 'hidden' || existing.ocr?.needsReview) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        // Only interrupted attempts with matching language, engine and scope share staged pages.
        const staged = await getUploadedPdfPageText(document.url, pageIndex, attempt).catch(() => null)
        options.onProgress?.({
          phase: 'recognizing',
          pageNumber,
          pageCount: pdf.numPages,
        })
        fatal = true
        await engine.start?.()
        fatal = false
        throwIfPdfOcrAborted(options.signal)
        const matchingEngine = (layer: PdfPageTextLayer) => pdfOcrEngineOf(layer) === engine.id &&
          (engine.id !== 'myna' || (engine.layoutVersion !== undefined &&
            layer.ocr?.modelRevision === engine.modelRevision && layer.ocr?.layoutVersion === engine.layoutVersion))
        const reusable = staged && matchingEngine(staged) ? staged : null
        if (reusable) {
          acceptedPages.push(pageIndex)
          const quality = pdfOcrPageQuality(reusable)
          recognizedCharacters += quality.characters
          if (quality.characters === 0 && !reusable.ocr?.blankPage) {
            issues.unrecognizedPages.push(pageNumber)
          }
          if (quality.characters > 0 && (!sourceText || reusable.ocr?.needsReview || (quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE))) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        const imageRegions = engine.id === 'myna' && native && visibility === 'visible' && hasImages
          ? pdfImageRegions(operatorList, pdfjs.OPS, pdfjs.Util.transform, viewport) : []
        const candidate = await engine.recognize(page, pageIndex, options.signal, native, visibility, hasImages, imageRegions)
        throwIfPdfOcrAborted(options.signal)
        if (!candidate) {
          if (!nativeUsable) {
            issues.unrecognizedPages.push(pageNumber)
          } else if (improvingPage) {
            issues.lowConfidencePages.push(pageNumber)
          }
          recognizedCharacters += existingQuality.characters
          continue
        }
        const protect = existing.hasStructuredContent || (native && !candidate.ocr) ||
          (priorEngine && (priorEngine !== engine.id || improvingPage || engine.id === 'myna'))
        if (protect && !isPdfOcrPageImprovement(existing, candidate, native)) {
          recognizedCharacters += existingQuality.characters
          if (improvingPage || priorEngine !== engine.id || existing.ocr?.needsReview || candidate.ocr?.needsReview) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        const quality = pdfOcrPageQuality(candidate)
        if (quality.characters === 0) {
          if (!candidate.ocr?.blankPage) {
            issues.unrecognizedPages.push(pageNumber)
          }
          // Store Myna's blank-page marker or source preview while preserving
          // any existing searchable layer.
          if (candidate.ocr?.engine === 'myna' && !existingQuality.characters) {
            await store(candidate)
          }
          continue
        }
        await store(candidate)
        recognizedCharacters += quality.characters
        if (!sourceText || candidate.ocr?.needsReview || (quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE)) {
          issues.lowConfidencePages.push(pageNumber)
        }
      } catch (error) {
        throwIfPdfOcrAborted(options.signal)
        if (fatal) {
          throw error
        }
        console.warn(`Unable to recognize PDF page ${pageNumber}:`, error)
        issues.failedPages.push(pageNumber)
        hasUsableText ||= Boolean(existingQuality.characters)
      } finally {
        page?.cleanup()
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
      finalizedPdfTextStatus(hasRecognizedText, issues.failedPages.length > 0),
      attempt,
      issues.failedPages.length || issues.unrecognizedPages.length || issues.lowConfidencePages.length
        ? {
          ...issues,
          engine: engine.id,
          language,
        } : undefined,
      acceptedPages,
    )
    return {
      document: updated,
      issues,
      retrySummary: improvePages.size ? {
        updated: acceptedPages.length,
        unchanged: improvePages.size - acceptedPages.length,
      } : undefined,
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

/** Compare confidence only for Tesseract retries. Myna uses explicit review flags. */
export function isPdfOcrPageImprovement(
  existing: PdfPageTextLayer,
  candidate: PdfPageTextLayer,
  native?: PdfPageTextLayer,
): boolean {
  if (native && !candidate.ocr) {
    const text = (layer: PdfPageTextLayer) => layer.blocks.map(block => block.text).join('').replace(/\s/gu, '')
    if (!text(candidate).includes(text(native))) {
      return false
    }
  }
  const current = pdfOcrPageQuality(existing)
  const next = pdfOcrPageQuality(candidate)
  if (existing.hasStructuredContent && !candidate.ocr) {
    return false
  }
  if (!candidate.ocr && (existing.ocr || !pdfOcrEngineOf(existing)) &&
      (next.confidence === null || next.confidence < LOW_OCR_CONFIDENCE)) {
    return false
  }
  if (existing.ocr || candidate.ocr) {
    // Engines score confidence differently. Protect coverage and Myna's structured layout.
    if (existing.ocr && !candidate.ocr && next.characters <= current.characters) {
      return false
    }
    return next.characters >= current.characters && (!candidate.ocr?.needsReview || Boolean(existing.ocr?.needsReview))
  }
  const currentConfidence = current.confidence ?? -1
  const nextConfidence = next.confidence ?? -1
  return next.characters >= current.characters &&
    nextConfidence >= currentConfidence &&
    (next.characters > current.characters || nextConfidence > currentConfidence)
}
