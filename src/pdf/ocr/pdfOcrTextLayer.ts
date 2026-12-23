import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import { pdfOcrEngineOf } from './pdfOcrEngine'

export const PDF_OCR_TEXT_LAYER_CLASS = 'pdf-ocr-text-layer'

type PdfOcrTextBlock = PdfPageTextLayer['blocks'][number]

export interface PdfOcrTextLine {
  text: string
  bounds: [number, number, number, number]
  sourceRuns: Array<{
    startOffset: number
    endOffset: number
    blockOrder: number
    sourceStartOffset: number
    sourceText: string
  }>
}

const lineSources = new WeakMap<Element, { line: PdfOcrTextLine;
  pageIndex: number }>()

/** Invert a rendered line offset without changing persisted OCR word boxes. */
export function pdfOcrSourcePoint(element: Element, offset: number) {
  const source = lineSources.get(element)
  const line = source?.line
  if (!line || element.textContent !== line.text || !Number.isSafeInteger(offset) || offset < 0 || offset >= line.text.length) {
    return null
  }
  const run = line.sourceRuns.find(run => offset >= run.startOffset && offset < run.endOffset)
  return run ? {
    pageIndex: source!.pageIndex,
    blockOrder: run.blockOrder,
    offset: run.sourceStartOffset + offset - run.startOffset,
    sourceText: run.sourceText,
  } : null
}

/** Translate persisted source offsets back into the selectable OCR line spans. */
export function pdfOcrDisplayRanges(overlay: HTMLElement, order: number, start: number, end: number) {
  const ranges: Array<{ node: Node;
    start: number;
    end: number }> = []
  for (const element of overlay.children) {
    const line = lineSources.get(element)?.line
    if (!line || element.textContent !== line.text) {
      continue
    }
    for (const run of line.sourceRuns) {
      if (run.blockOrder !== order) {
        continue
      }
      const from = Math.max(start, run.sourceStartOffset)
      const to = Math.min(end, run.sourceStartOffset + run.endOffset - run.startOffset)
      if (to > from) {
        ranges.push({
          node: element,
          start: run.startOffset + from - run.sourceStartOffset,
          end: run.startOffset + to - run.sourceStartOffset,
        })
      }
    }
  }
  return ranges
}

/** Distinguish persisted OCR words from native PDF.js text blocks. */
export function hasPdfOcrText(layer: PdfPageTextLayer): boolean {
  return layer.schemaVersion === 2 || pdfOcrEngineOf(layer) !== undefined
}

/** Add selectable transparent OCR lines over one textless PDF.js page.
 *
 * Tesseract stores word boxes, but independently sized word spans produce
 * overlapping native selection glyphs. Joining each persisted line and fitting
 * its measured text to the union of those boxes mirrors PDF.js's text-layer
 * strategy while keeping one parent transform for page-scale changes.
 */
export function renderPdfOcrTextLayer(
  page: HTMLElement,
  textLayer: HTMLElement,
  layer: PdfPageTextLayer,
): HTMLElement | null {
  page.querySelector(`.${PDF_OCR_TEXT_LAYER_CLASS}`)?.remove()
  if (layer.blocks.length === 0) {
    return null
  }

  const scale = pdfOcrLayerScale(
    layer.width,
    layer.height,
    textLayer.offsetWidth,
    textLayer.offsetHeight,
  )
  const overlay = page.ownerDocument.createElement('div')
  overlay.className = PDF_OCR_TEXT_LAYER_CLASS
  if (layer.ocr) {
    overlay.dataset.ocrEngine = layer.ocr.engine
  }
  overlay.style.width = `${layer.width}px`
  overlay.style.height = `${layer.height}px`
  overlay.style.transform = `scale(${scale.x}, ${scale.y})`

  const measurement = page.ownerDocument.createElement('canvas').getContext('2d')
  for (const line of pdfOcrTextLines(layer.blocks, pdfOcrEngineOf(layer) === undefined)) {
    // Regional Myna blocks are newline-terminated, so a line never spans turns.
    const rotation = layer.ocr?.blockRotations?.[line.sourceRuns[0].blockOrder] ?? layer.ocr?.textRotation ?? 0
    const vertical = rotation === 90 || rotation === 270
    const [left, top, width, height] = line.bounds
    const fontSize = vertical ? width : height
    const text = page.ownerDocument.createElement('span')
    text.dir = 'auto'
    text.textContent = line.text
    lineSources.set(text, {
      line,
      pageIndex: layer.pageIndex,
    })
    text.style.fontFamily = 'sans-serif'
    text.style.fontSize = `${fontSize}px`
    text.style.left = `${left + (rotation === 90 || rotation === 180 ? width : 0)}px`
    text.style.top = `${top + (rotation === 180 || rotation === 270 ? height : 0)}px`
    let stretch = 1
    if (measurement) {
      measurement.font = `${fontSize}px sans-serif`
      stretch = pdfOcrTextScale(vertical ? height : width, measurement.measureText(line.text).width)
    }
    text.style.transform = `rotate(${rotation}deg) scaleX(${stretch})`
    overlay.append(text)
    const lineBreak = page.ownerDocument.createElement('br')
    lineBreak.setAttribute('role', 'presentation')
    overlay.append(lineBreak)
  }

  page.append(overlay)
  return overlay
}

export function clearPdfOcrTextLayers(viewer: HTMLElement): void {
  viewer.querySelectorAll(`.${PDF_OCR_TEXT_LAYER_CLASS}`).forEach((layer) => layer.remove())
}

/** Return a PDF.js text layer only after its asynchronous render is complete. */
export function renderedPdfTextLayer(
  viewer: HTMLElement,
  pageNumber: number,
): HTMLElement | null {
  const textLayer = viewer.querySelector<HTMLElement>(
    `.page[data-page-number="${pageNumber}"] .textLayer`,
  )
  return textLayer?.querySelector('.endOfContent') ? textLayer : null
}

export function renderedPdfOcrTextLayer(
  viewer: HTMLElement,
  pageNumber: number,
): HTMLElement | null {
  return viewer.querySelector<HTMLElement>(
    `.page[data-page-number="${pageNumber}"] .${PDF_OCR_TEXT_LAYER_CLASS}`,
  )
}

/** Prefer derived OCR text for mixed PDFs, then fall back to usable native text. */
export function renderedPdfSearchLayer(
  viewer: HTMLElement,
  pageNumber: number,
): HTMLElement | null {
  const ocrLayer = renderedPdfOcrTextLayer(viewer, pageNumber)
  if (ocrLayer) {
    return ocrLayer
  }
  const textLayer = renderedPdfTextLayer(viewer, pageNumber)
  return textLayer?.textContent?.trim() ? textLayer : null
}

/** Convert ordered OCR word boxes into selectable line runs without changing persistence. */
export function pdfOcrTextLines(blocks: readonly PdfOcrTextBlock[], native = false): PdfOcrTextLine[] {
  const lines: PdfOcrTextLine[] = []
  let lineBlocks: PdfOcrTextBlock[] = []

  const finishLine = () => {
    if (lineBlocks.length === 0) {
      return
    }
    const left = Math.min(...lineBlocks.map((block) => block.bounds[0]))
    const top = Math.min(...lineBlocks.map((block) => block.bounds[1]))
    const right = Math.max(...lineBlocks.map((block) => block.bounds[0] + block.bounds[2]))
    const bottom = Math.max(...lineBlocks.map((block) => block.bounds[1] + block.bounds[3]))
    let text = ''
    const sourceRuns: PdfOcrTextLine['sourceRuns'] = []
    for (const block of lineBlocks) {
      const value = block.text.replace(/[\r\n]+/gu, '')
      if (!native && text && !/\s$/u.test(text) && !/^\s/u.test(value)) {
        text += ' '
      }
      for (const match of block.text.matchAll(/[^\r\n]+/gu)) {
        const startOffset = text.length
        text += match[0]
        sourceRuns.push({
          startOffset,
          endOffset: text.length,
          blockOrder: block.order,
          sourceStartOffset: match.index,
          sourceText: block.text,
        })
      }
    }
    text = text.trimEnd()
    if (text) {
      lines.push({
        text,
        bounds: [left, top, right - left, bottom - top],
        sourceRuns,
      })
    }
    lineBlocks = []
  }

  for (const block of [...blocks].sort((a, b) => a.order - b.order)) {
    const [left, top, width, height] = block.bounds
    // Native items already carry their own spacing. Zero-advance letters
    // still have source offsets, and empty EOLs delimit separate highlights.
    if (native && !block.text.trim() && /[\r\n]/u.test(block.text)) {
      finishLine()
      continue
    }
    const advance = native && width === 0 ? 1 : width
    if (
      !block.text || advance <= 0 || height <= 0 ||
      ![left, top, advance, height].every(Number.isFinite)
    ) {
      continue
    }
    lineBlocks.push(width === advance ? block : {
      ...block,
      bounds: [left, top, advance, height],
    })
    if (/[\r\n]/u.test(block.text)) {
      finishLine()
    }
  }
  finishLine()
  return lines
}

export function pdfOcrTextScale(targetWidth: number, measuredWidth: number): number {
  return targetWidth > 0 && measuredWidth > 0 ? targetWidth / measuredWidth : 1
}

export function pdfOcrLayerScale(
  sourceWidth: number,
  sourceHeight: number,
  renderedWidth: number,
  renderedHeight: number,
): { x: number;
  y: number } {
  if (sourceWidth <= 0 || sourceHeight <= 0 || renderedWidth <= 0 || renderedHeight <= 0) {
    return {
      x: 1,
      y: 1,
    }
  }
  return {
    x: renderedWidth / sourceWidth,
    y: renderedHeight / sourceHeight,
  }
}
