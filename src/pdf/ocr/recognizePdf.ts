import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  mixedBaselines,
  nativeTextTurn,
  type Turn,
  restoreDisplayBoxes,
  verifiesRotationRepair,
} from './nativeOrientation'
import {
  canRecoverRegions,
  hasNonGridGraphics,
  regionalTables,
} from './regionalTables'
import { annotationLines } from './regionalAnnotations'
import { hasBrokenArabicMapping } from '../nativeArabic'
import {
  isMynaCorrection,
  pageText,
  preservesReferences,
  retainsStructure,
  matchesNativeTable,
  textDamage,
} from './mynaTextQuality'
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
  type PdfOcrEngine,
} from './pdfOcrEngine'
import { throwIfPdfAborted } from '../pdfAbort'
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
      const priorEngine = existing && pdfOcrEngineOf(existing)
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
        const { content: sourceText, visibility, mixed, hasImages, operatorList } = await inspectPdfPage(page, pdfjs.OPS)
        // Unmappable mixed text needs a raster pass. Never forward the unfiltered layer.
        const repairTextOnly = !existing && defaultTesseractPass && !hasImages
        const nativeUsable = Boolean(sourceText && visibility !== 'hidden' && (mixed || hasUsableNativePdfText(sourceText)))
        const display = page.getViewport({ scale: 1 })
        const turn = engine.id === 'myna' && nativeUsable && sourceText
          ? nativeTextTurn(sourceText, display.transform) : 0
        const rotation = turn ? (page.rotate - turn + 360) % 360 : undefined
        const viewport = turn ? page.getViewport({
          scale: 1,
          rotation,
        }) : display
        const native = (nativeUsable || (repairTextOnly && visibility !== 'hidden')) && sourceText
          ? pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, viewport.width, viewport.height, viewport.transform, page, mixed)
          : undefined
        if (native && defaultTesseractPass) {
          // Repair empty imports and filtered native text without replacing a
          // previous OCR result, even an image-only Myna page.
          const needsNativeRepair = mixed || previousLength === 0
          const hasSavedRecognition = Boolean(priorEngine || existing?.ocr)
          const useNative = needsNativeRepair && !hasSavedRecognition
          if (useNative) {
            await store(native)
            hasUsableText ||= pdfOcrPageQuality(native).characters > 0
          }
          const retained = useNative ? native : existing
          if (retained && (retained.ocr?.needsReview || hasBrokenArabicMapping(pageText(retained)))) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        if (existing && defaultTesseractPass && sourceText && !hasImages) {
          if (visibility === 'hidden' || existing.ocr?.needsReview || hasBrokenArabicMapping(pageText(existing))) {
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
          if (!sourceText || layer.ocr?.needsReview || weakConfidence || hasBrokenArabicMapping(pageText(layer))) {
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
          ? pdfImageRegions(operatorList, pdfjs.OPS, pdfjs.Util.transform, viewport) : null
        const split = engine.id === 'myna' && native && sourceText && !turn && !mixed &&
          visibility === 'visible' && !hasImages && display.transform && mixedBaselines(sourceText, display.transform)
        const annotated = Boolean(split && operatorList.fnArray.includes(pdfjs.OPS.beginAnnotation))
        const graphics = annotated || Boolean(split && hasNonGridGraphics(operatorList, pdfjs.OPS))
        // With no image crops, the whole-page pass keeps a source preview
        // for painted annotations and small vector art missed by ink density.
        const preserveImages = graphics || (hasImages && imageRegions?.length !== 0)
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
        // Keep the ordinary pass for ambiguous regions, scans and artwork.
        // The extra renders are sequential and use the same page pixel budget.
        if (split && native && candidate.ocr) {
          const sourcePage = page
          const regionLayer = (content: TextContent, angle: Turn) => {
            const view = sourcePage.getViewport({
              scale: 1,
              rotation: (sourcePage.rotate - angle + 360) % 360,
            })
            return pageTextLayer(pdfjs.Util.transform, content, pageIndex, view.width, view.height, view.transform, sourcePage)
          }
          const groups = new Map<Turn, PdfPageTextLayer>()
          for (const [angle, content] of split.groups) {
            groups.set(angle, regionLayer(content, angle))
          }
          const regional = await regionalTables(candidate, regionLayer(split.upright, 0), groups,
            (layer, angle, bounds) => engine.recognize(sourcePage, pageIndex, options.signal,
              layer, visibility, false, [], (sourcePage.rotate - angle + 360) % 360, bounds),
            graphics).catch(error => {
            throwIfPdfAborted(options.signal)
            console.warn('Myna could not verify rotated tables', error)
          })
          throwIfPdfAborted(options.signal)
          const annotations = annotated && regional
            ? annotationLines(operatorList, pdfjs.OPS, display, candidate) : []
          if (regional?.ocr?.readingLayout && annotations) {
            // A regional result has already passed stricter, per-region coverage
            // checks. Comparing it to the sideways character count rewards noise.
            if (existing && !canRecoverRegions(existing, native, candidate, graphics ? regional : undefined)) {
              recordPage(existing, pdfOcrPageQuality(existing))
              continue
            }
            for (const line of annotations) {
              regional.blocks.push({
                ...line,
                order: regional.blocks.length,
              })
              regional.ocr.blockRotations?.push(0)
              regional.ocr.readingLayout.push({
                kind: 'paragraph',
                value: [line.text.trim()],
              })
            }
            await store(regional)
            recordPage(regional, pdfOcrPageQuality(regional))
            continue
          }
        }
        const quality = pdfOcrPageQuality(candidate)
        // Confidence covers recognized words only. A lone page number can score 100%.
        const sameTesseract = priorEngine === 'tesseract' && engine.id === 'tesseract'
        const degraded = existing && sameTesseract && lostCoverage(existing, previousLength, candidate, quality, language)
        const switchingEngine = priorEngine !== engine.id
        const compareOcr = priorEngine && (switchingEngine || improvingPage || engine.id === 'myna')
        const savedArabic = existing && native && /\p{Script=Arabic}/u.test(pageText(existing))
        const protectNativeText = native && (!candidate.ocr || savedArabic)
        const requireImprovement = existing?.structure || protectNativeText || compareOcr
        let rejected = existing && (requireImprovement
          ? !isPdfOcrPageImprovement(existing, candidate, native, sourceText ?? undefined)
          : !preservesReferences(pageText(existing), pageText(candidate)))
        if (rejected && existing && turn && native && sourceText && !hasImages && !mixed) {
          const sourcePage = page
          const repaired = await verifiesRotationRepair(existing, candidate, native, async () => {
            const original = pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, display.width, display.height, display.transform, sourcePage)
            // An untouched native import can be verified without a second render.
            if (!existing.ocr) {
              return original
            }
            return engine.recognize(sourcePage, pageIndex, options.signal, original, visibility)
          })
          throwIfPdfAborted(options.signal)
          rejected = !repaired
        }
        if (degraded || rejected) {
          const flagged = existing?.ocr?.needsReview || candidate.ocr?.needsReview
          const damaged = existing && hasBrokenArabicMapping(pageText(existing))
          if (degraded || improvingPage || switchingEngine || flagged || damaged ||
              (existing && !preservesReferences(pageText(existing), pageText(candidate)))) {
            issues.lowConfidencePages.push(pageNumber)
          }
          continue
        }
        // An empty Myna result may still carry artwork or an intentional blank.
        const preserveLayout = candidate.ocr && previousLength === 0
        if (quality.characters > 0 || preserveLayout || !existing) {
          await store(restoreDisplayBoxes(candidate, turn))
        }
        recordPage(candidate, quality)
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

// Older pages lack a language tag. Allow shorter results for a clear script
// change, but never if fewer than one in ten characters survived.
function lostCoverage(
  existing: PdfPageTextLayer,
  previousLength: number,
  candidate: PdfPageTextLayer,
  next: ReturnType<typeof pdfOcrPageQuality>,
  language: PdfOcrLanguage,
) {
  if (next.characters * 2 >= previousLength) {
    return false
  }
  if (next.characters * 10 < previousLength || (next.confidence ?? 0) < LOW_OCR_CONFIDENCE) {
    return true
  }
  const requested = language === 'ara' ? /(?=\p{L})\p{Script=Arabic}/u : /\p{Script=Latin}/u
  const matches = (layer: PdfPageTextLayer) => layer.blocks.some(block => requested.test(block.text))
  return matches(existing) || !matches(candidate)
}

/** Compare confidence only for Tesseract retries. Myna uses explicit review flags. */
export function isPdfOcrPageImprovement(
  existing: PdfPageTextLayer,
  candidate: PdfPageTextLayer,
  native?: PdfPageTextLayer,
  source?: TextContent,
): boolean {
  if (native && !candidate.ocr) {
    const text = (layer: PdfPageTextLayer) => layer.blocks.map(block => block.text).join('').replace(/\s/gu, '')
    if (!text(candidate).includes(text(native))) {
      return false
    }
  }
  const current = pdfOcrPageQuality(existing)
  const next = pdfOcrPageQuality(candidate)
  if (!retainsStructure(existing, candidate)) {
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
    if (candidate.ocr?.needsReview && !existing.ocr?.needsReview) {
      return false
    }
    const before = pageText(existing)
    const after = pageText(candidate)
    if (candidate.ocr && native && source && /\p{Script=Arabic}/u.test(before)) {
      // A legacy export may join a numeric cell to a flight code. Compare
      // both representations with the PDF before relaxing the digit check.
      const compact = (value: string) => value.normalize('NFC').replace(/\s/gu, '')
      // New table boundaries can split previously joined quantities.
      // Require the saved characters and the original positioned items.
      if (candidate.ocr.readingLayout?.some(block => block.kind === 'table') &&
          (compact(before) === compact(after) || compact(before) === compact(pageText(native))) &&
          matchesNativeTable(candidate, native)) {
        return true
      }
      const original = source.items.map(item => 'str' in item ? item.str : '').join('')
      if (/[\uFB50-\uFDFF\uFE70-\uFEFC]/u.test(original) && compact(after) === compact(pageText(native))) {
        const unchanged = compact(before) === compact(after)
        const matchesSource = compact(before) === compact(original)
        const newlyDamaged = hasBrokenArabicMapping(after) && !hasBrokenArabicMapping(before)
        return unchanged || (matchesSource && !newlyDamaged)
      }
    }
    if (!preservesReferences(before, after)) {
      return false
    }
    if (candidate.ocr && (existing.ocr || hasBrokenArabicMapping(before))) {
      const previousDamage = textDamage(before)
      const nextDamage = textDamage(after)
      if (next.characters < current.characters || (previousDamage >= 2 && nextDamage < previousDamage)) {
        return isMynaCorrection(before, after)
      }
      return nextDamage <= previousDamage
    }
    return next.characters >= current.characters
  }
  if (!preservesReferences(pageText(existing), pageText(candidate))) {
    return false
  }
  const currentConfidence = current.confidence ?? -1
  const nextConfidence = next.confidence ?? -1
  return next.characters >= current.characters &&
    nextConfidence >= currentConfidence &&
    (next.characters > current.characters || nextConfidence > currentConfidence)
}
