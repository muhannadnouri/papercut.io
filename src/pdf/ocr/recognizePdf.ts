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

/** An interrupted job can outlive a model upgrade. Only reuse pages with
 * the same recognition and layout rules, including previews without text. */
function matchesEngine(layer: PdfPageTextLayer, engine: PdfOcrEngine) {
  if (engine.id === 'tesseract') {
    return pdfOcrEngineOf(layer) === 'tesseract'
  }
  return engine.layoutVersion !== undefined && layer.ocr?.engine === 'myna' &&
    layer.ocr.modelRevision === engine.modelRevision && layer.ocr.layoutVersion === engine.layoutVersion
}

/** Run one engine through the shared PDF page budget, storage and finalization.
 * The default fills image-only pages. An explicit region-aware engine can also
 * reconcile missing image text against an existing native layer. */
export async function recognizePdfDocument(
  document: UploadedDocument,
  language: PdfOcrLanguage,
  options: PdfRecognitionOptions = {},
): Promise<PdfRecognitionResult> {
  const finalized = document.textStatus === 'recognition-required' ||
    document.textStatus === 'recognition-available' || document.textStatus === 'ready'
  if (document.sourceKind !== 'pdf' || !finalized) {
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
    let hasPreview = false
    let hasUsableText = false
    const issues: PdfRecognitionIssues = {
      failedPages: [],
      unrecognizedPages: [],
      lowConfidencePages: [],
    }
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      throwIfPdfOcrAborted(options.signal)
      const pageIndex = pageNumber - 1
      const existing = await getUploadedPdfPageText(document.url, pageIndex)
      const existingQuality = pdfOcrPageQuality(existing)
      // Empty candidates never replace searchable text. A retained page still
      // counts toward readiness, including pages outside a targeted retry.
      hasUsableText ||= Boolean(existingQuality.characters)
      if (improvePages.size && !improvePages.has(pageNumber)) {
        hasPreview ||= Boolean(existing.hasPreview)
        continue
      }
      const priorEngine = pdfOcrEngineOf(existing)
      const improvingPage = improvePages.has(pageNumber)
      const defaultTesseractPass = engine.id === 'tesseract' && !improvingPage
      let jobFailure = false
      async function store(layer: PdfPageTextLayer) {
        jobFailure = true
        await storeUploadedPdfPageText(document.url, layer, attempt)
        acceptedPages.push(pageIndex)
        jobFailure = false
      }
      let page
      try {
        page = await pdf.getPage(pageNumber)
        const { content: sourceText, visibility, mixed, hasImages, operatorList } = await inspectPdfPage(page, pdfjs.OPS)
        // Unmappable mixed text needs a raster pass. Never forward the unfiltered layer.
        const nativeUsable = Boolean(sourceText && visibility !== 'hidden' && (mixed || hasUsableNativePdfText(sourceText)))
        const viewport = page.getViewport({ scale: 1 })
        const native = nativeUsable && sourceText
          ? pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, viewport.width, viewport.height, viewport.transform, page, mixed)
          : undefined
        if (native && defaultTesseractPass) {
          // Repair empty imports and filtered native text without replacing a
          // previous OCR result, even an image-only Myna page.
          const needsNativeRepair = mixed || existingQuality.characters === 0
          const hasSavedRecognition = Boolean(priorEngine || existing.ocr)
          if (needsNativeRepair && !hasSavedRecognition && pdfOcrPageQuality(native).characters > 0) {
            await store(native)
            hasUsableText = true
          }
          continue
        }
        if (defaultTesseractPass && sourceText && !hasImages) {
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
        jobFailure = true
        await engine.start?.()
        jobFailure = false
        throwIfPdfOcrAborted(options.signal)
        // Resumed and newly accepted pages must produce the same review list.
        function recordPage(layer: PdfPageTextLayer, quality: ReturnType<typeof pdfOcrPageQuality>) {
          if (quality.characters === 0) {
            hasPreview ||= Boolean(layer.hasPreview || layer.ocr?.readingLayout?.some(block =>
              block.kind === 'pagePreview' || block.kind === 'figure'))
            if (!layer.ocr?.blankPage) {
              issues.unrecognizedPages.push(pageNumber)
            }
            return
          }
          hasUsableText = true
          const weakConfidence = quality.confidence !== null && quality.confidence < LOW_OCR_CONFIDENCE
          if (!sourceText || layer.ocr?.needsReview || weakConfidence) {
            issues.lowConfidencePages.push(pageNumber)
          }
        }
        if (staged && matchesEngine(staged, engine)) {
          acceptedPages.push(pageIndex)
          recordPage(staged, pdfOcrPageQuality(staged))
          continue
        }
        const inspectNativeImages = engine.id === 'myna' && native && visibility === 'visible' && hasImages
        const imageRegions = inspectNativeImages
          ? pdfImageRegions(operatorList, pdfjs.OPS, pdfjs.Util.transform, viewport) : []
        const candidate = await engine.recognize(page, pageIndex, options.signal, native, visibility, hasImages, imageRegions)
        throwIfPdfOcrAborted(options.signal)
        if (!candidate) {
          if (!nativeUsable) {
            issues.unrecognizedPages.push(pageNumber)
          } else if (improvingPage) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        const quality = pdfOcrPageQuality(candidate)
        // A language change can legitimately shorten a page. Reject a collapse
        // in coverage when Tesseract also reports weak recognition.
        const sameTesseract = priorEngine === 'tesseract' && engine.id === 'tesseract'
        const lostMostText = quality.characters * 2 < existingQuality.characters
        const degraded = sameTesseract && lostMostText && (quality.confidence ?? 0) < LOW_OCR_CONFIDENCE
        const switchingEngine = priorEngine !== engine.id
        const compareOcr = priorEngine && (switchingEngine || improvingPage || engine.id === 'myna')
        const protectNativeText = native && !candidate.ocr
        const requireImprovement = existing.hasStructuredContent || protectNativeText || compareOcr
        const rejected = requireImprovement && !isPdfOcrPageImprovement(existing, candidate, native)
        if (degraded || rejected) {
          const flagged = existing.ocr?.needsReview || candidate.ocr?.needsReview
          if (degraded || improvingPage || switchingEngine || flagged) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        // An empty Myna result may still carry artwork or an intentional blank.
        const preserveLayout = candidate.ocr && existingQuality.characters === 0
        if (quality.characters > 0 || preserveLayout) {
          await store(candidate)
        }
        recordPage(candidate, quality)
      } catch (error) {
        throwIfPdfOcrAborted(options.signal)
        if (jobFailure) {
          throw error
        }
        console.warn(`Unable to recognize PDF page ${pageNumber}:`, error)
        issues.failedPages.push(pageNumber)
      } finally {
        if (acceptedPages.at(-1) !== pageIndex) {
          hasPreview ||= Boolean(existing.hasPreview)
        }
        page?.cleanup()
      }
    }

    // Skipping a page is not a successful retry. Keep its prior warning unless
    // this run produced a new diagnosis or actually replaced the page.
    if (document.ocrReview) {
      const handled = new Set([...acceptedPages.map(index => index + 1), ...issues.failedPages,
        ...issues.unrecognizedPages, ...issues.lowConfidencePages])
      for (const key of ['failedPages', 'unrecognizedPages', 'lowConfidencePages'] as const) {
        issues[key].push(...document.ocrReview[key].filter(page => !handled.has(page)))
      }
    }
    if (!hasUsableText && hasPreview) {
      issues.imageOnly = true
    } else if (!hasUsableText) {
      throw new PdfRecognitionNoTextError(issues)
    }
    options.onProgress?.({
      phase: 'indexing',
      pageNumber: pdf.numPages,
      pageCount: pdf.numPages,
    })
    throwIfPdfOcrAborted(options.signal)
    const hasWarnings = issues.failedPages.length + issues.unrecognizedPages.length + issues.lowConfidencePages.length > 0
    const updated = await finalizeUploadedPdf(
      document.url,
      document.title,
      pdf.numPages,
      undefined,
      finalizedPdfTextStatus(hasUsableText, issues.failedPages.length > 0),
      attempt,
      issues.imageOnly || hasWarnings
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
  if (existing.hasStructuredContent && !candidate.ocr?.readingLayout?.some(block =>
    block.kind === 'pagePreview' ? block.value?.art : block.kind !== 'paragraph')) {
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
