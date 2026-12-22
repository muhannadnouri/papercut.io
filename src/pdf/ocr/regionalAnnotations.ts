import type { PDFOperatorList } from 'pdfjs-dist/types/src/display/api'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

type Operators = Record<'beginAnnotation' | 'endAnnotation' | 'showText' | 'showSpacedText' |
  'nextLineShowText' | 'nextLineSetSpacingShowText', number>

/** Stamps paint text outside getTextContent(). Keep a whole-page OCR line
 * only when its position and complete text agree with the painted glyphs.
 * Never import popup comments or hidden metadata. In particular, a partial
 * reading of "NOT APPROVED" must not become an approval. */
export function annotationLines(
  list: Pick<PDFOperatorList, 'fnArray' | 'argsArray'>,
  ops: Operators,
  viewport: { convertToViewportPoint(x: number, y: number): number[] },
  base: PdfPageTextLayer,
) {
  const lines = new Set<PdfPageTextLayer['blocks'][number]>()
  let rect: number[] | undefined
  let text = ''
  const compact = (s: string) => s.normalize('NFC').replace(/\s/gu, '')
  for (const [i, op] of list.fnArray.entries()) {
    if (op === ops.beginAnnotation) {
      const bounds = list.argsArray[i]?.[1]
      if (!Array.isArray(bounds) || bounds.length !== 4 || !bounds.every(Number.isFinite)) {
        return
      }
      rect = [...viewport.convertToViewportPoint(bounds[0], bounds[1]),
        ...viewport.convertToViewportPoint(bounds[2], bounds[3])]
      text = ''
    } else if (rect && op === ops.endAnnotation) {
      const [x, y, r, b] = rect
      if (compact(text)) {
        const line = base.blocks.find(({ bounds: [left, top, width, height], text: value }) =>
          left + width / 2 >= Math.min(x, r) && left + width / 2 <= Math.max(x, r) &&
          top + height / 2 >= Math.min(y, b) && top + height / 2 <= Math.max(y, b) &&
          compact(value) === compact(text))
        if (!line || !line.text.endsWith('\n') || lines.has(line)) {
          return
        }
        lines.add(line)
      }
      rect = undefined
    } else if (rect && (op === ops.showText || op === ops.showSpacedText ||
        op === ops.nextLineShowText || op === ops.nextLineSetSpacingShowText)) {
      for (const glyph of list.argsArray[i].flat()) {
        if (typeof glyph === 'number') {
          continue
        }
        if (typeof glyph?.unicode !== 'string') {
          return
        }
        text += glyph.unicode
      }
    }
  }
  return rect ? undefined : [...lines]
}
