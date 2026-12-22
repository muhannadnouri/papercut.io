import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

export type Turn = 0 | 90 | 180 | 270

/** Measure the displayed baseline. A PDF's Rotate entry may already correct
 * sideways text. Mixed baselines and vertical writing need regional layout. */
export function nativeTextTurn(content: TextContent, viewport: number[]): Turn {
  let turn: Turn | undefined
  if (!viewport) {
    return 0
  }
  for (const item of content.items) {
    if (!('str' in item) || !item.str.trim()) {
      continue
    }
    const current = baselineTurn(item, viewport)
    if (!current || (turn !== undefined && turn !== current)) {
      return 0
    }
    turn = current
  }
  return turn ?? 0
}

function baselineTurn(item: Extract<TextContent['items'][number], { str: string }>, viewport: number[]): Turn | undefined {
  if (item.dir === 'ttb' || !item.transform) {
    return
  }
  const [a, b, c, d] = viewport
  const [x, y] = item.transform
  const angle = Math.atan2(b * x + d * y, a * x + c * y) * 180 / Math.PI
  const quarter = Math.round(angle / 90) * 90
  if (Number.isFinite(angle) && Math.abs(angle - quarter) <= 3 && (x || y)) {
    return ((quarter + 360) % 360) as Turn
  }
}

/** Keep empty EOLs and space runs in their original orientation. Dropping
 * them before native Arabic assembly can reverse names and join words.
 * A marginal label alone is insufficient evidence for a rotated grid. */
export function mixedBaselines(content: TextContent, viewport: number[]) {
  const groups = new Map<Turn, TextContent>()
  for (const item of content.items) {
    if (!('str' in item)) {
      continue
    }
    const turn = baselineTurn(item, viewport)
    if (turn === undefined) {
      return
    }
    let group = groups.get(turn)
    if (!group) {
      group = {
        ...content,
        items: [],
      }
      groups.set(turn, group)
    }
    group.items.push(item)
  }
  const upright = groups.get(0)
  groups.delete(0)
  if (!upright?.items.some(item => 'str' in item && item.str.trim()) || !groups.size ||
      [...groups.values()].some(group => group.items.filter(item => 'str' in item && item.str.trim()).length < 6)) {
    return
  }
  return {
    upright,
    groups,
  }
}

type Bounds = PdfPageTextLayer['blocks'][number]['bounds']

/** Use the same inverse transform for region checks and selectable text. */
export function displayBounds(layer: PdfPageTextLayer, turn: Turn, bounds: Bounds): Bounds {
  const [x, y, w, h] = bounds
  const right = Math.max(0, layer.width - x - w)
  const bottom = Math.max(0, layer.height - y - h)
  switch (turn) {
    case 90: return [bottom, x, h, w]
    case 180: return [right, bottom, w, h]
    case 270: return [y, right, h, w]
    default: return bounds
  }
}

/** Recognition, masks and figure crops use upright coordinates. Only the
 * selectable boxes return to the PDF.js display frame before persistence.
 * The OCR reader can additionally rotate its own image-only fallback. */
export function restoreDisplayBoxes(layer: PdfPageTextLayer, turn: Turn): PdfPageTextLayer {
  if (!turn || !layer.ocr) {
    return layer
  }
  const { width, height } = layer
  const sideways = turn !== 180
  return {
    ...layer,
    width: sideways ? height : width,
    height: sideways ? width : height,
    ocr: {
      ...layer.ocr,
      textRotation: ((layer.ocr.textRotation + turn) % 360) as Turn,
    },
    blocks: layer.blocks.map(block => ({
      ...block,
      bounds: displayBounds(layer, turn, block.bounds),
    })),
  }
}

/** A sideways hybrid pass can add phantom lines, so the correct reading
 * may be shorter and have fewer apparent headings. Only replace an old
 * native import or flagged Myna result if the old viewport reproduces it and the upright pass
 * contains exactly the original PDF text. Never discard a figure or table. */
export async function verifiesRotationRepair(
  existing: PdfPageTextLayer,
  candidate: PdfPageTextLayer,
  native: PdfPageTextLayer,
  replay: () => Promise<PdfPageTextLayer | null>,
) {
  const old = existing.ocr
  if (!candidate.ocr || candidate.ocr.needsReview || candidate.ocr.textRotation ||
      !candidate.ocr.readingLayout?.some(b => b.kind === 'table')) {
    return false
  }
  if (old) {
    if (!old.needsReview || old.textRotation || (old.layoutVersion ?? 0) >= 16 ||
        candidate.ocr.modelRevision !== old.modelRevision) {
      return false
    }
  } else if (existing.blocks.some(block => block.confidence !== null)) {
    return false
  }
  const protectedKinds = ['figure', 'table', 'contents', 'footnote']
  if (protectedKinds.some(kind => existing.structure?.[kind] || old?.readingLayout?.some(b => b.kind === kind))) {
    return false
  }
  const compact = (layer: PdfPageTextLayer) => layer.blocks.map(b => b.text).join('').replace(/\s/gu, '')
  if (compact(native) !== compact(candidate)) {
    return false
  }
  return sameSourceBlocks(existing, await replay())
}

export function sameSourceBlocks(existing: PdfPageTextLayer, prior: PdfPageTextLayer | null) {
  return prior?.blocks.length === existing.blocks.length && prior.blocks.every((block, i) => {
    const saved = existing.blocks[i]
    return block.order === saved.order && block.confidence === saved.confidence &&
      block.text === saved.text && block.bounds.every((v, axis) => Math.abs(v - saved.bounds[axis]) < 0.01) &&
      JSON.stringify(block.styles ?? []) === JSON.stringify(saved.styles ?? [])
  })
}
