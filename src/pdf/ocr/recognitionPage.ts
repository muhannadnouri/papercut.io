import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  mixedBaselines,
  nativeTextTurn,
  type Turn,
} from './nativeOrientation'
import {
  hasNonGridGraphics,
  regionalTables,
} from './regionalTables'
import { annotationLines } from './regionalAnnotations'
import type { PDFPageProxy } from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import type { loadPdfJs } from '../pdfJs'
import type { PdfOcrEngine } from './pdfOcrEngine'
import {
  inspectPdfPage,
  pageTextLayer,
} from '../pdfImport'
import {
  pdfImageRegions,
  hasUsableNativePdfText,
} from './pdfOcrReadiness'
import { throwIfPdfAborted } from '../pdfAbort'

type PdfJs = Awaited<ReturnType<typeof loadPdfJs>>

/** Keep display coordinates separate from the upright raster used for recognition. */
export async function preparePage(page: PDFPageProxy, pageIndex: number, pdfjs: PdfJs,
  engine: PdfOcrEngine, repairEmpty: boolean) {
  const { content: sourceText, visibility, mixed, hasImages, operatorList } = await inspectPdfPage(page, pdfjs.OPS)
  // Unmappable mixed text needs a raster pass. Never forward the unfiltered layer.
  const repairTextOnly = repairEmpty && !hasImages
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
  return {
    page,
    pageIndex,
    pdfjs,
    sourceText,
    native,
    nativeUsable,
    mixed,
    hasImages,
    visibility,
    turn,
    display,
    rotation,
    imageRegions,
    preserveImages,
    split,
    annotated,
    graphics,
    operatorList,
  }
}

export type PreparedPage = Awaited<ReturnType<typeof preparePage>>

/** Recover only source-verified regions. Keep the ordinary pass on ambiguous
 * geometry or a failed extra render. Cancellation still ends the whole job. */
export async function recognizeRegions(
  prepared: PreparedPage,
  candidate: PdfPageTextLayer,
  engine: PdfOcrEngine,
  signal?: AbortSignal,
) {
  const { page: sourcePage, pageIndex, pdfjs, split, graphics, annotated, operatorList, display, visibility } = prepared
  if (!split || !candidate.ocr) {
    return
  }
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
    (layer, angle, bounds) => engine.recognize(sourcePage, pageIndex, signal,
      layer, visibility, false, [], (sourcePage.rotate - angle + 360) % 360, bounds),
    graphics).catch(error => {
    throwIfPdfAborted(signal)
    console.warn('Myna could not verify rotated tables', error)
  })
  throwIfPdfAborted(signal)
  const annotations = annotated && regional
    ? annotationLines(operatorList, pdfjs.OPS, display, candidate) : []
  if (regional?.ocr?.readingLayout && regional.ocr.blockRotations && annotations) {
    return {
      regional,
      annotations,
      rotations: regional.ocr.blockRotations,
      layout: regional.ocr.readingLayout,
    }
  }
}
