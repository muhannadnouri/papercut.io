import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  matchesNativeTable,
  pageText,
  textDamage,
} from './mynaTextQuality'
import {
  restoreDisplayBoxes,
  type Turn,
} from './nativeOrientation'

type Block = PdfPageTextLayer['blocks'][number]
type Layout = NonNullable<NonNullable<PdfPageTextLayer['ocr']>['readingLayout']>
type Rect = [number, number, number, number]

function regionBounds(blocks: Block[]): Rect {
  const rect: Rect = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { text, bounds: [x,y,w,h] } of blocks) {
    if (text.trim()) {
      rect[0] = Math.min(rect[0], x)
      rect[1] = Math.min(rect[1], y)
      rect[2] = Math.max(rect[2], x+w)
      rect[3] = Math.max(rect[3], y+h)
    }
  }
  return rect
}

/** Independent tables with the same angle can look like one wide grid.
 * Missing body cells or a second table make that interpretation unsafe. */
function verifiedTable(native: PdfPageTextLayer, result: PdfPageTextLayer) {
  const ocr = result.ocr
  if (!ocr || ocr.needsReview || ocr.textRotation || !ocr.readingLayout ||
      !matchesNativeTable(result, native) || textDamage(pageText(result)) >= 2) {
    return
  }
  if (pageText(native).replace(/\s/gu, '') !== pageText(result).replace(/\s/gu, '')) {
    return
  }
  const layout = ocr.readingLayout.filter(b => b.kind !== 'pagePreview')
  const tables = layout.filter(b => b.kind === 'table')
  const value = tables[0]?.value
  if (tables.length !== 1 || Array.isArray(value) || !value?.rows ||
      value.rows.slice(value.headers ?? 0).some(row => row.some(cell => !cell?.trim())) ||
      layout.some(b => b.kind === 'figure')) {
    return
  }
  return layout
}

interface Region {
  turn: Turn
  blocks: Block[]
  layout: Layout
}

/** Only accept simple upright lines above or below a grid. In particular
 * don't move overprinted annotations or side columns into a footer. */
function uprightLines(native: PdfPageTextLayer): Region[] {
  const lines: Region[] = []
  const encoder = new TextEncoder()
  let runs: Block[] = []
  function finish() {
    const text = runs.map(b => b.text).join('').trimEnd()
    if (text.trim()) {
      const [x,y,right,bottom] = regionBounds(runs)
      let bytes = 0
      const styles = runs.flatMap(run => {
        const offset = bytes
        bytes += encoder.encode(run.text).length
        return (run.styles ?? []).map(style => ({
          ...style,
          start: offset + style.start,
          end: offset + style.end,
        }))
      })
      const length = encoder.encode(text).length
      lines.push({
        turn: 0,
        blocks: [{
          text: text + '\n',
          bounds: [x, y, right-x, bottom-y],
          order: 0,
          confidence: null,
          styles: styles.filter(style => style.end <= length),
        }],
        layout: [{
          kind: 'paragraph',
          value: [text],
        }],
      })
    }
    runs = []
  }
  for (const block of native.blocks) {
    runs.push(block)
    if (block.text.endsWith('\n')) {
      finish()
    }
  }
  finish()
  return lines
}

export async function regionalTables(
  base: PdfPageTextLayer,
  upright: PdfPageTextLayer,
  groups: Map<Turn, PdfPageTextLayer>,
  read: (native: PdfPageTextLayer, turn: Turn, rect: Rect) => Promise<PdfPageTextLayer | null>,
  hasGraphics: boolean,
): Promise<PdfPageTextLayer | undefined> {
  const layout = base.ocr?.readingLayout
  if (!base.ocr || !layout || layout.some(b => ['figure','table','footnote','contents'].includes(b.kind)) ||
      textDamage(pageText(upright)) >= 2) {
    return
  }
  const lines = uprightLines(upright)
  if (!lines.length || lines.some(({ blocks: [{ bounds: [x,y,w,h] }] }) =>
    x < 0 || y < 0 || w <= 0 || h <= 0 || x+w > base.width || y+h > base.height)) {
    return
  }
  const tables: Region[] = []
  for (const [turn, native] of groups) {
    const result = await read(native, turn, regionBounds(native.blocks))
    const reading = result && verifiedTable(native, result)
    if (!result || !reading || result.blocks.some(block => !block.text.endsWith('\n'))) {
      return
    }
    const { blocks } = restoreDisplayBoxes(result, turn)
    const [left, top, right, bottom] = regionBounds(blocks)
    for (const other of [...lines, ...tables]) {
      const [x, y, r, b] = regionBounds(other.blocks)
      if (y < bottom && b > top && (!other.turn || (x < right && r > left))) {
        return
      }
    }
    tables.push({
      turn,
      blocks,
      layout: reading,
    })
  }
  // Parallel grids follow the surrounding text direction.
  const rtl = /^\P{L}*\p{Script=Arabic}/u.test(pageText(upright))
  const regions = [...lines, ...tables].sort((a,b) => {
    const [x,y,,bottom] = regionBounds(a.blocks)
    const [left,top,,end] = regionBounds(b.blocks)
    if (a.turn && b.turn && y < end && top < bottom) {
      return rtl ? left-x : x-left
    }
    return y-top
  })
  const previews = layout.filter(b => b.kind === 'pagePreview').map(b =>
    hasGraphics ? b : {
      ...b,
      value: {
        ...b.value,
        art: false,
        uncovered: false,
      },
    })
  return {
    ...base,
    schemaVersion: 2,
    blocks: regions.flatMap(r => r.blocks).map((block, order) => ({
      ...block,
      order,
    })),
    ocr: {
      ...base.ocr,
      blankPage: false,
      textRotation: 0,
      blockRotations: regions.flatMap(r => r.blocks.map(() => r.turn)),
      needsReview: hasGraphics && previews.some(p => !Array.isArray(p.value) && p.value?.uncovered),
      readingLayout: [...previews, ...regions.flatMap(r => r.layout)],
    },
  }
}
