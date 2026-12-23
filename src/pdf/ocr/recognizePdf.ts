import { preparePage } from './recognitionPage'
import {
  evaluateReplacement,
  nativeRepair,
  LOW_OCR_CONFIDENCE,
  pdfOcrPageQuality,
} from './recognitionReplacement'
import { hasBrokenArabicMapping } from '../nativeArabic'
import { pageText } from './mynaTextQuality'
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
  finalizedPdfTextStatus,
} from './pdfOcrReadiness'
import {
  pdfOcrEngineOf,
  type PdfOcrEngine,
} from './pdfOcrEngine'
import { throwIfPdfAborted } from '../pdfAbort'
import {
  createTesseractPdfOcrEngine,
  type PdfOcrLanguage,
} from './tesseractOcr'

export { pdfOcrRenderScale } from './tesseractOcr'

export { pdfOcrPageQuality, isPdfOcrPageImprovement } from './recognitionReplacement'

export const PDF_OCR_NO_TEXT = 'pdf-ocr-no-text'

export interface PdfRecognitionProgress {
  phase: 'preparing' | 'recognizing' | 'indexing'
  pageNumber: number
  pageCount: number
  completed?: number
  targets?: number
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
  onStarted?: () => void
  onInterrupted?: (attempt: string) => boolean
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

  throwIfPdfAborted(options.signal)
  options.onProgress?.({
    phase: 'preparing',
    pageNumber: 0,
    pageCount: document.sections,
  })
  const attempt = options.attempt ?? newPdfRecognitionAttempt()
  await beginUploadedPdfRecognition(document.url, attempt)
  options.onStarted?.()
  const discard = () => discardUploadedPdfRecognition(document.url, attempt).catch(() => undefined)
  const abort = () => {
    void discard()
  }
  options.signal?.addEventListener('abort', abort, { once: true })
  try {
    throwIfPdfAborted(options.signal)
    return await recognizePdfAttempt(document, language, options, attempt)
  } catch (error) {
    const canRetry = !options.signal?.aborted && !(error instanceof PdfRecognitionNoTextError)
    if (!canRetry || !options.onInterrupted?.(attempt)) {
      await discard()
    }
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
    throwIfPdfAborted(options.signal)
    const acceptedPages: number[] = []
    let hasPreview = false
    let hasUsableText = false
    const issues: PdfRecognitionIssues = {
      failedPages: [],
      unrecognizedPages: [],
      lowConfidencePages: [],
    }
    let completed = 0
    const targets = improvePages.size || pdf.numPages
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      throwIfPdfAborted(options.signal)
      const pageIndex = pageNumber - 1
      const existing = await readRecognitionLayer(document.url, pageIndex)
      const previousLength = existing ? pdfOcrPageQuality(existing).characters : 0
      // Empty candidates never replace searchable text. A retained page still
      // counts toward readiness, including pages outside a targeted retry.
      hasUsableText ||= Boolean(previousLength)
      if (existing && improvePages.size && !improvePages.has(pageNumber)) {
        hasPreview ||= Boolean(existing?.hasPreview)
        continue
      }
      const improvingPage = improvePages.has(pageNumber)
      const defaultTesseractPass = engine.id === 'tesseract' && !improvingPage
      // Repairs outside a targeted retry don't count toward its progress.
      const target = !improvePages.size || improvingPage
      options.onProgress?.({
        phase: 'recognizing',
        pageNumber,
        pageCount: pdf.numPages,
        completed,
        targets,
      })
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
        const prepared = await preparePage(page, pageIndex, pdfjs, engine, !existing && defaultTesseractPass)
        const { sourceText, native, nativeUsable, visibility, rotation, imageRegions, preserveImages } = prepared
        const repair = defaultTesseractPass && nativeRepair(prepared, existing, previousLength)
        if (repair) {
          if (repair.kind === 'accept') {
            await store(repair.layer)
            hasUsableText ||= pdfOcrPageQuality(repair.layer).characters > 0
            if (hasBrokenArabicMapping(pageText(repair.layer))) {
              issues.lowConfidencePages.push(pageNumber)
            }
          } else if (repair.kind === 'review') {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        // Only interrupted attempts with matching language, engine and scope share staged pages.
        jobFailure = true
        const staged = await readRecognitionLayer(document.url, pageIndex, attempt)
        await engine.start?.()
        jobFailure = false
        throwIfPdfAborted(options.signal)
        // Resumed and newly accepted pages must produce the same review list.
        function recordPage(layer: PdfPageTextLayer) {
          const quality = pdfOcrPageQuality(layer)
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
          if (!sourceText || layer.ocr?.needsReview || weakConfidence || hasBrokenArabicMapping(pageText(layer))) {
            issues.lowConfidencePages.push(pageNumber)
          }
        }
        if (staged && matchesEngine(staged, engine)) {
          acceptedPages.push(pageIndex)
          recordPage(staged)
          continue
        }
        const candidate = await engine.recognize(page, pageIndex, options.signal, native, visibility, preserveImages, imageRegions ?? [], rotation)
        throwIfPdfAborted(options.signal)
        if (!candidate) {
          if (!nativeUsable) {
            issues.unrecognizedPages.push(pageNumber)
          } else if (improvingPage) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        const decision = await evaluateReplacement({
          prepared,
          existing,
          candidate,
          engine,
          language,
          improvingPage,
          previousLength,
          signal: options.signal,
        })
        throwIfPdfAborted(options.signal)
        if (decision.kind === 'review') {
          issues.lowConfidencePages.push(pageNumber)
        } else if (decision.kind === 'accept') {
          await store(decision.layer)
          recordPage(decision.layer)
        } else if (decision.layer) {
          recordPage(decision.layer)
        }
      } catch (error) {
        throwIfPdfAborted(options.signal)
        if (jobFailure) {
          throw error
        }
        console.warn(`Unable to recognize PDF page ${pageNumber}:`, error)
        issues.failedPages.push(pageNumber)
      } finally {
        if (target) {
          completed++
        }
        if (acceptedPages.at(-1) !== pageIndex) {
          hasPreview ||= Boolean(existing?.hasPreview)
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
    throwIfPdfAborted(options.signal)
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
    const updatedTargets = acceptedPages.filter(index => improvePages.has(index + 1)).length
    return {
      document: updated,
      issues,
      retrySummary: improvePages.size ? {
        updated: updatedTargets,
        unchanged: improvePages.size - updatedTargets,
      } : undefined,
    }
  } finally {
    options.signal?.removeEventListener('abort', cancel)
    await engine.close().catch(() => undefined)
    await loadingTask.destroy().catch(() => undefined)
  }
}

// Missing staged rows are normal. Only rebuild committed data when native
// validation reports a missing or corrupt layer. Propagate I/O and SQL failures.
async function readRecognitionLayer(url: string, index: number, attempt?: string) {
  try {
    return await getUploadedPdfPageText(url, index, attempt)
  } catch (error) {
    const missingStage = attempt && error === 'No staged recognition for this page'
    if (missingStage || String(error).startsWith('pdf-layer-repair:')) {
      return null
    }
    throw error
  }
}
