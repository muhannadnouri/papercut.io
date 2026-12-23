import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  hasProtectedContent,
  matchesNativeTable,
  pageText,
  textDamage,
} from './mynaTextQuality'
import {
  displayBounds,
  restoreDisplayBoxes,
  sameSourceBlocks,
  type Turn,
} from './nativeOrientation'

type Block = PdfPageTextLayer['blocks'][number]
type Layout = NonNullable<NonNullable<PdfPageTextLayer['ocr']>['readingLayout']>
type Rect = [number, number, number, number]

function regionBounds(blocks: Block[]): Rect {
  const rect: Rect = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { text, bounds: [x, y, w, h] } of blocks) {
    if (text.trim()) {
      rect[0] = Math.min(rect[0], x)
      rect[1] = Math.min(rect[1], y)
      rect[2] = Math.max(rect[2], x + w)
      rect[3] = Math.max(rect[3], y + h)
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
      const [x, y, right, bottom] = regionBounds(runs)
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
          bounds: [x, y, right - x, bottom - y],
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
  if (!base.ocr || !layout || hasProtectedContent(base) ||
      textDamage(pageText(upright)) >= 2) {
    return
  }
  const lines = uprightLines(upright)
  const outsidePage = lines.some(line => {
    const [x, y, width, height] = line.blocks[0].bounds
    return x < 0 || y < 0 || width <= 0 || height <= 0 || x + width > base.width || y + height > base.height
  })
  if (!lines.length || outsidePage) {
    return
  }
  const tables: Region[] = []
  for (const [turn, native] of groups) {
    // Reject damaged glyphs or upright text crossing the proposed grid
    // before rendering another page. The final OCR bounds are checked below.
    const bounds = regionBounds(native.blocks)
    const [x, y, rightEdge, bottomEdge] = bounds
    const [, start, , height] = displayBounds(native, turn, [x, y, rightEdge - x, bottomEdge - y])
    if (pageText(native).includes('\uFFFD') || lines.some(line => {
      const [, top, , h] = line.blocks[0].bounds
      return top < start + height && top + h > start
    })) {
      return
    }
    const result = await read(native, turn, bounds)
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
  const regions = [...lines, ...tables].sort((a, b) => {
    const [x, y, , bottom] = regionBounds(a.blocks)
    const [left, top, , end] = regionBounds(b.blocks)
    if (a.turn && b.turn && y < end && top < bottom) {
      return rtl ? left - x : x - left
    }
    return y - top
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

/** The ordinary whole-page pass doubles as a replay of pre-regional Myna.
 * Compare stored source lines, including formatting, before replacing them.
 * A flattened layout by itself cannot prove that a user never edited it. */
export function canRecoverRegions(
  existing: PdfPageTextLayer,
  native: PdfPageTextLayer,
  base: PdfPageTextLayer,
  replay?: PdfPageTextLayer,
) {
  const old = existing.ocr
  // A regional pass can miss stamps while keeping the table. Only refresh a
  // reproducible regional result, before adding the verified stamp lines.
  if (replay && old?.blockRotations?.length &&
      old.modelRevision === replay.ocr?.modelRevision && !hasProtectedContent(existing, 'replayed-table')) {
    return sameSourceBlocks(existing, replay) &&
      JSON.stringify(old.blockRotations) === JSON.stringify(replay.ocr?.blockRotations)
  }
  if (hasProtectedContent(existing)) {
    return false
  }
  if (!old) {
    return !existing.blocks.length || sameSourceBlocks(existing, native)
  }
  return !old.textRotation && !old.blockRotations?.length &&
    old.modelRevision === base.ocr?.modelRevision && sameSourceBlocks(existing, base)
}

/** PDF.js also emits paths for clipping and cell borders. Only collapse
 * the preview when painted paths form repeated rectangular grid edges.
 * Unknown drawing encodings keep the original artwork visible. */
export function hasNonGridGraphics(
  list: { fnArray: number[];
    argsArray: unknown[][] },
  ops: { constructPath: number;
    endPath: number;
    shadingFill: number;
    fill: number;
    stroke: number },
) {
  const cells: Rect[] = []
  const xs = new Set<number>()
  const ys = new Set<number>()
  for (const [index, op] of list.fnArray.entries()) {
    if (op === ops.shadingFill) {
      return true
    }
    if (op !== ops.constructPath) {
      continue
    }
    const args = list.argsArray[index]
    if (!Array.isArray(args)) {
      return true
    }
    const [paint, paths] = args
    if (paint === ops.endPath) {
      continue
    }
    // PDF.js DrawOPS sequence: moveTo, three lineTo commands, closePath.
    const path = Array.isArray(paths) && paths.length === 1 && paths[0]
    if (!(path instanceof Float32Array) || path.length !== 13 ||
        path[0] !== 0 || path[3] !== 1 || path[6] !== 1 || path[9] !== 1 || path[12] !== 4 ||
        path[1] !== path[10] || path[2] !== path[5] || path[4] !== path[7] || path[8] !== path[11]) {
      return true
    }
    const width = Math.abs(path[1] - path[4])
    const height = Math.abs(path[2] - path[8])
    if (paint === ops.stroke) {
      const left = Math.min(path[1], path[4])
      const top = Math.min(path[2], path[8])
      cells.push([left, top, Math.max(path[1], path[4]), Math.max(path[2], path[8])])
      xs.add(left)
      ys.add(top)
    } else if (paint === ops.fill && Math.min(width, height) <= 1) {
      if (width < height) {
        xs.add(path[1])
      } else {
        ys.add(path[2])
      }
    } else {
      return true
    }
  }
  if (!cells.length) {
    return xs.size + ys.size > 0 && (xs.size < 2 || ys.size < 3)
  }
  // An extra box can increase both coordinate counts. Require a complete
  // lattice with shared edges before hiding the source preview.
  const isComplete = xs.size >= 2 && ys.size >= 3 && cells.length === xs.size * ys.size
  if (!isComplete) {
    return true
  }
  cells.sort(([x, y], [u, v]) => y - v || x - u)
  const columns = xs.size
  return cells.some(([left, top, right, bottom], index) => {
    if (!(left < right && top < bottom)) {
      return true
    }
    const previous = cells[index - 1]
    const above = cells[index - columns]
    const joinsLeft = index % columns === 0 ||
      (previous[2] === left && previous[1] === top && previous[3] === bottom)
    const joinsAbove = !above || (above[3] === top && above[0] === left && above[2] === right)
    return !joinsLeft || !joinsAbove
  })
}
