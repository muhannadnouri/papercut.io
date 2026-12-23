import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  type PreparedPage,
  recognizeRegions,
} from './recognitionPage'
import {
  restoreDisplayBoxes,
  verifiesRotationRepair,
} from './nativeOrientation'
import { canRecoverRegions } from './regionalTables'
import { hasBrokenArabicMapping } from '../nativeArabic'
import {
  isMynaPageCorrection,
  pageText,
  preservesPageReferences,
  retainsStructure,
  matchesNativeTable,
  textDamage,
} from './mynaTextQuality'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  pdfOcrEngineOf,
  type PdfOcrEngine,
} from './pdfOcrEngine'
import type { PdfOcrLanguage } from './tesseractOcr'
import { pageTextLayer } from '../pdfImport'

export const LOW_OCR_CONFIDENCE = 0.5

interface ReplacementInput {
  prepared: PreparedPage
  candidate: PdfPageTextLayer
  existing: PdfPageTextLayer | null
  engine: PdfOcrEngine
  language: PdfOcrLanguage
  improvingPage: boolean
  previousLength: number
  signal?: AbortSignal
}

type Decision =
  | { kind: 'accept';
    layer: PdfPageTextLayer }
  | { kind: 'retain';
    layer?: PdfPageTextLayer }
  | { kind: 'review' }

/** The default Tesseract pass fills gaps. Never replace a saved OCR
 * layer with native text, even if the only saved content is an image. */
export function nativeRepair(prepared: PreparedPage, existing: PdfPageTextLayer | null, previousLength: number): Decision | undefined {
  const { native, mixed, sourceText, hasImages, visibility } = prepared
  if (!native && !(existing && sourceText && !hasImages)) {
    return
  }
  const recognized = existing && (pdfOcrEngineOf(existing) || existing.ocr)
  if (native && !recognized && (mixed || previousLength === 0)) {
    return {
      kind: 'accept',
      layer: native,
    }
  }
  const damaged = existing && (existing.ocr?.needsReview || hasBrokenArabicMapping(pageText(existing)))
  return visibility === 'hidden' || damaged ? { kind: 'review' } : { kind: 'retain' }
}

/** Choose between verified regions and the whole-page result. Storage and review reconciliation
 * stay with the job so cancellation cannot publish an intermediate pass. */
export async function evaluateReplacement(input: ReplacementInput): Promise<Decision> {
  const { prepared, candidate, existing, engine, signal, previousLength } = input
  const { native, graphics, turn } = prepared
  const recovery = await recognizeRegions(prepared, candidate, engine, signal)
  if (recovery && native) {
    const { regional, annotations, rotations, layout } = recovery
    // Replay the old lines before appending newly verified annotations.
    if (existing && !canRecoverRegions(existing, native, candidate, graphics ? regional : undefined)) {
      return {
        kind: 'retain',
        layer: existing,
      }
    }
    if (existing && !retainsStructure(existing, regional, ['pagePreview'])) {
      return { kind: 'review' }
    }
    for (const line of annotations) {
      regional.blocks.push({
        ...line,
        order: regional.blocks.length,
      })
      rotations.push(0)
      layout.push({
        kind: 'paragraph',
        value: [line.text.trim()],
      })
    }
    return {
      kind: 'accept',
      layer: regional,
    }
  }

  if (existing) {
    const rejected = await rejectionReason(input, existing)
    if (rejected) {
      return rejected
    }
    // An empty Myna page may still carry artwork or an intentional blank.
    if (!pdfOcrPageQuality(candidate).characters && !(candidate.ocr && previousLength === 0)) {
      return {
        kind: 'retain',
        layer: candidate,
      }
    }
  }
  return {
    kind: 'accept',
    layer: restoreDisplayBoxes(candidate, turn),
  }
}

async function rejectionReason(input: ReplacementInput, existing: PdfPageTextLayer): Promise<Decision | undefined> {
  const { prepared, engine, candidate, language, previousLength, improvingPage } = input
  const { native, sourceText } = prepared
  const priorEngine = pdfOcrEngineOf(existing)
  const sameTesseract = priorEngine === 'tesseract' && engine.id === 'tesseract'
  // Confidence covers only recognized words. A lone page number can score 100%.
  if (sameTesseract && lostCoverage(existing, previousLength, candidate, pdfOcrPageQuality(candidate), language)) {
    return { kind: 'review' }
  }
  const switchingEngine = priorEngine !== engine.id
  const compareOcr = priorEngine && (switchingEngine || improvingPage || engine.id === 'myna')
  const before = pageText(existing)
  const protectNative = native && (!candidate.ocr || /\p{Script=Arabic}/u.test(before))
  const compare = existing.structure || protectNative || compareOcr
  const accepted = compare
    ? isPdfOcrPageImprovement(existing, candidate, native, sourceText ?? undefined)
    : preservesPageReferences(existing, candidate) || (candidate.ocr && isMynaPageCorrection(existing, candidate))
  if (accepted || await rotationRepair(input, existing)) {
    return
  }
  const flagged = existing.ocr?.needsReview || candidate.ocr?.needsReview
  if (improvingPage || switchingEngine || flagged || hasBrokenArabicMapping(before) ||
      !preservesPageReferences(existing, candidate)) {
    return { kind: 'review' }
  }
  return { kind: 'retain' }
}

async function rotationRepair(input: ReplacementInput, existing: PdfPageTextLayer) {
  const { prepared, candidate, engine, signal } = input
  const { page, pageIndex, turn, native, sourceText, display, hasImages, mixed, visibility, pdfjs } = prepared
  if (!turn || !native || !sourceText || hasImages || mixed || !retainsStructure(existing, candidate, ['pagePreview'])) {
    return false
  }
  return verifiesRotationRepair(existing, candidate, native, async () => {
    const original = pageTextLayer(pdfjs.Util.transform, sourceText, pageIndex, display.width, display.height, display.transform, page)
    // An untouched native import can be verified without a second render.
    return existing.ocr ? engine.recognize(page, pageIndex, signal, original, visibility) : original
  })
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
    if (candidate.ocr && native && source && verifiedNativeRepair(before, after, candidate, native, source)) {
      return true
    }
    if (candidate.ocr && (existing.ocr || hasBrokenArabicMapping(before))) {
      const previousDamage = textDamage(before)
      const nextDamage = textDamage(after)
      if (next.characters < current.characters || (previousDamage >= 2 && nextDamage < previousDamage)) {
        return isMynaPageCorrection(existing, candidate)
      }
      return nextDamage <= previousDamage && preservesPageReferences(existing, candidate)
    }
    return next.characters >= current.characters && (preservesPageReferences(existing, candidate) ||
      Boolean(candidate.ocr && isMynaPageCorrection(existing, candidate)))
  }
  if (!preservesPageReferences(existing, candidate)) {
    return false
  }
  const currentConfidence = current.confidence ?? -1
  const nextConfidence = next.confidence ?? -1
  return next.characters >= current.characters &&
    nextConfidence >= currentConfidence &&
    (next.characters > current.characters || nextConfidence > currentConfidence)
}

function verifiedNativeRepair(before: string, after: string, candidate: PdfPageTextLayer,
  native: PdfPageTextLayer, source: TextContent) {
  // A legacy export may join a numeric cell to a flight code. Compare
  // both representations with the PDF before relaxing the digit check.
  const compact = (value: string) => value.normalize('NFC').replace(/\s/gu, '')
  // New table boundaries can split previously joined quantities.
  // Require the saved characters and the original positioned items.
  if (candidate.ocr?.readingLayout?.some(block => block.kind === 'table') &&
      (compact(before) === compact(after) || compact(before) === compact(pageText(native))) &&
      matchesNativeTable(candidate, native)) {
    return true
  }
  if (!/\p{Script=Arabic}/u.test(before)) {
    return false
  }
  const original = source.items.map(item => 'str' in item ? item.str : '').join('')
  if (/[\uFB50-\uFDFF\uFE70-\uFEFC]/u.test(original) && compact(after) === compact(pageText(native))) {
    const unchanged = compact(before) === compact(after)
    const matchesSource = compact(before) === compact(original)
    const newlyDamaged = hasBrokenArabicMapping(after) && !hasBrokenArabicMapping(before)
    return unchanged || (matchesSource && !newlyDamaged)
  }
  return false
}
