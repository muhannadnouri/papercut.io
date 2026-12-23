import {
  numericReferences,
  brokenGlyph,
  hasBrokenArabicMapping,
} from '../nativeArabic'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

// PDF.js splits runs even inside a word. Only explicit line endings separate runs.
export function pageText(layer: Pick<PdfPageTextLayer, 'blocks'>) {
  return layer.blocks.map(block => block.text).join('').normalize('NFC')
}

/** One strong signal or two weaker ones justify comparing a second reading.
 * This is evidence of damaged text, not a confidence score or a review flag. */
export function textDamage(text: string): number {
  let damage = !text.includes('\uFFFD') && hasBrokenArabicMapping(text) ? 2 : 0
  for (const line of text.split('\n')) {
    // Broken glyphs inside a word, including stray punctuation and OCR digit substitutions.
    damage += 2 * (line.match(/\uFFFD|\p{L}[{}|:;]{2,3}\p{L}|\p{L}0{2}\p{L}/gu)?.length ?? 0)
    // Repeated lower/upper/lower glyph confusion in otherwise lowercase prose.
    damage += line.match(/\b[li][A-Z]{2}[a-z]{2,}|\p{L}[{}|:;]\p{L}/gu)?.length ?? 0
    // Isolated lowercase pairs and split page references. Exclude initials,
    // letter-spaced headings, mathematical expressions and spaced thousands.
    if (!/[=+×÷∑]/u.test(line)) {
      damage += line.match(/\b[a-z][ \t][a-z]\b/gu)?.length ?? 0
      damage += line.match(/(?:^|[^\p{Nd}])\p{Nd}(?:[ \t]\p{Nd}){2,}(?!\p{Nd})/gu)?.length ?? 0
    }
  }
  // A short OCR insertion at a line break can split one word. Never treat
  // a normal switch between Latin and Arabic prose as corruption.
  damage += 2 * (text.match(/[a-z]{2}\n[^\S\n]*(?!(?:\p{Script=Latin}|\p{Script=Arabic}))[\p{L}\p{M}]{1,2}\n[a-z]{2}/gu)?.length ?? 0)
  return damage
}

// Count occurrences, not just distinct words. Repeating a paragraph must not
// compensate for losing another one, even when the total length increases.
function retainsWords(before: string, after: string) {
  function words(line: string) {
    // Letter-spaced running headers often become a single word in fresh OCR.
    const text = /^[A-Z ]+$/.test(line) ? line.replaceAll(' ', '') : line
    return text.toLowerCase().match(/[\p{L}\p{M}]{3,}/gu) ?? []
  }
  // A complete answer like "No" or "لا" has no long tokens. Count these
  // lines independently so repeated answers cannot cover a missing one.
  const shortLines = new Map<string, number>()
  const available = new Map<string, number>()
  for (const line of after.split('\n')) {
    const tokens = words(line)
    if (!tokens.length && /\p{L}/u.test(line)) {
      const key = line.trim().toLowerCase()
      shortLines.set(key, (shortLines.get(key) ?? 0) + 1)
    }
    for (const word of tokens) {
      available.set(word, (available.get(word) ?? 0) + 1)
    }
  }
  let total = 0
  let retained = 0
  for (const line of before.split('\n')) {
    const tokens = words(line)
    const shortAnswer = !tokens.length && /\p{L}/u.test(line) && !textDamage(line)
    if (shortAnswer) {
      const key = line.trim().toLowerCase()
      const remaining = shortLines.get(key) ?? 0
      if (!remaining) {
        return false
      }
      shortLines.set(key, remaining - 1)
    }
    const start = retained
    for (const word of tokens) {
      const count = available.get(word) ?? 0
      available.set(word, count - 1)
      if (count > 0) {
        retained++
      } else if (count <= -2) {
        // Repeated omissions are unlikely repairs.
        return false
      }
    }
    if (tokens.length && start === retained && !textDamage(line)) {
      return false
    }
    total += tokens.length
  }
  // Permit isolated OCR substitutions, but losing a whole line fails above.
  const minimumRetainedWords = total * 0.9
  return total > 0 && retained >= minimumRetainedWords
}

// Keep adjacent tab-separated cells together. A flattened reference list
// would accept swapping two city names while leaving their totals in place.
function labelWords(text: string) {
  return text.toLowerCase().match(/[\p{L}\p{M}]+/gu) ?? []
}

function referenceRows(text: string) {
  const rows = []
  for (const line of text.split('\n')) {
    const parts = line.split('\t')
    const cells = parts.map(numericReferences)
    if (cells.some(cell => cell.length)) {
      rows.push({
        cells,
        labels: parts.map(labelWords),
      })
    }
  }
  return rows
}

function preservesReferences(before: string, after: string) {
  const saved = referenceRows(before)
  if (!saved.length) {
    return true
  }
  const next = referenceRows(after)
  if (saved.length !== next.length) {
    return false
  }
  const survivingWords = new Set(labelWords(after))
  return saved.every(({ cells, labels }, i) => {
    const row = next[i]
    if (JSON.stringify(cells) !== JSON.stringify(row.cells)) {
      return false
    }
    // Permit corrected spellings, but never move a surviving label off its row.
    return labels.every((cell, j) => {
      const words = new Set(row.labels[j])
      return cell.every(label => !survivingWords.has(label) || words.has(label))
    })
  })
}

function hasTable(layer: PdfPageTextLayer) {
  return layer.structure?.table || layer.ocr?.readingLayout?.some(b => b.kind === 'table')
}

/** A scan can add a missing total to an invoice. Require every original
 * block in order and a separate, previously empty area for each addition. */
export function preservesPageReferences(saved: PdfPageTextLayer, next: PdfPageTextLayer) {
  // Myna ends every cell with a newline. Without the saved rows, comparing
  // numbers alone would allow labels to trade places. Require a positioned replay.
  const positioned = hasTable(saved) && saved.blocks.some(b => /\p{Nd}/u.test(b.text))
  if (!positioned && preservesReferences(pageText(saved), pageText(next))) {
    return true
  }
  if (next.blocks.length < saved.blocks.length || saved.width !== next.width || saved.height !== next.height) {
    return false
  }
  let index = 0
  const turn = (layer: PdfPageTextLayer, i: number) => layer.ocr?.blockRotations?.[i] ?? layer.ocr?.textRotation ?? 0
  const occupied = saved.blocks.map(b => b.bounds)
  for (const [position, { text, bounds }] of next.blocks.entries()) {
    const original = saved.blocks[index]
    const matchesText = original && (original.text === text || (index === saved.blocks.length - 1 && text === original.text + '\n'))
    if (matchesText && bounds.every((v, i) => v === original.bounds[i]) && turn(saved, index) === turn(next, position)) {
      index++
      continue
    }
    if (next.blocks.length === saved.blocks.length) {
      return false
    }
    // An insertion inside an existing run can silently turn 12 into 123.
    if ((position && !next.blocks[position - 1].text.endsWith('\n')) ||
        (position + 1 < next.blocks.length && !text.endsWith('\n'))) {
      return false
    }
    const [x, y, w, h] = bounds
    if (!text.trim() || w <= 0 || h <= 0 ||
        occupied.some(([left, top, width, height]) =>
          x < left + width && left < x + w && y < top + height && top < y + h)) {
      return false
    }
    occupied.push(bounds)
  }
  return index === saved.blocks.length
}

// Hybrid comparison and persistence must agree on what counts as a repair.
// A spaced digit sequence in a table may represent independent cells.
export function isMynaPageCorrection(saved: PdfPageTextLayer, next: PdfPageTextLayer) {
  const before = pageText(saved)
  const after = pageText(next)
  return isMynaCorrection(before, after) && ((!hasTable(saved) && !hasTable(next)) || preservesPageReferences(saved, next))
}

/** Require positive evidence before giving up native text or accepting fewer
 * characters. A missing footnote or line can be shorter than the tolerance. */
export function isMynaCorrection(before: string, after: string) {
  const damage = textDamage(before)
  if (damage < 2 || textDamage(after) >= damage) {
    return false
  }
  const length = (text: string) => text.replace(/\s/gu, '').length
  const previous = length(before)
  const next = length(after)
  // A correction may close gaps or restore letters, but should stay close in size.
  const lengthTolerance = previous * 0.05
  if (Math.abs(next - previous) > lengthTolerance) {
    return false
  }
  // Permit a damaged letter-spaced reference to close up within its line.
  const joined = before.replace(/(?<!\p{Nd})\p{Nd}(?: \p{Nd}){2,}(?!\p{Nd})/gu,
    group => group.replaceAll(' ', ''))
  if (!preservesReferences(joined, after) || (!numericReferences(before).length && numericReferences(after).length)) {
    return false
  }
  return repairsOnlyMissingLetters(before, after) || retainsWords(before, after)
}

/** A short label can have no intact words. Walk the strings together so
 * only missing glyphs can change, even if the replacement uses two UTF-16 units. */
function repairsOnlyMissingLetters(before: string, after: string) {
  if (!hasBrokenArabicMapping(before)) {
    return false
  }
  const replacement = after[Symbol.iterator]()
  for (const original of before) {
    const next = replacement.next().value
    if (next === original) {
      continue
    }
    if (!next || !brokenGlyph.test(original) || !/(?=\p{L})\p{Script=Arabic}/u.test(next)) {
      return false
    }
  }
  return replacement.next().done === true
}

/** Stored pages expose counts while live results carry layout blocks. */
export function hasProtectedContent(layer: PdfPageTextLayer, exception?: 'replayed-table') {
  const kinds = ['figure', 'contents', 'footnote']
  if (!exception) {
    kinds.push('table')
  }
  return kinds.some(kind => layer.structure?.[kind] || layer.ocr?.readingLayout?.some(b => b.kind === kind))
}

/** Stored layers expose counts without image bytes. Fresh results have the
 * full layout. Protect the same blocks when comparing either representation. */
export function retainsStructure(existing: PdfPageTextLayer, candidate: PdfPageTextLayer, only?: string[]) {
  function counts(layer: PdfPageTextLayer) {
    if (layer.structure) {
      return layer.structure
    }
    const result: Record<string, number> = {}
    for (const block of layer.ocr?.readingLayout ?? []) {
      const decorative = block.kind === 'pagePreview' && !Array.isArray(block.value) && !block.value?.art && !block.value?.uncovered
      if (block.kind !== 'paragraph' && !decorative) {
        result[block.kind] = (result[block.kind] ?? 0) + 1
      }
    }
    return result
  }
  const available = counts(candidate)
  return Object.entries(counts(existing)).every(([kind, count]) => (only && !only.includes(kind)) || (available[kind] ?? 0) >= count)
}

/** Native PDF drawing order can put the footer first. Match each line to
 * consecutive source items by text and position, regardless of reading order.
 * A one-point tolerance accommodates rounding between PDF.js and Rust. */
export function matchesNativeTable(next: PdfPageTextLayer, native: PdfPageTextLayer) {
  // Match the sidecar's f32 coordinates before rounding half-point boundaries.
  const key = (text: string, x: number, y: number) => `${Math.round(Math.fround(x))},${Math.round(Math.fround(y))}:${text}`
  const lines = new Map(next.blocks.map(({ text, bounds: [x, y, w, h] }) =>
    [key(text.trim(), x, y), [x + w, y + h]]))
  if (lines.size !== next.blocks.length) {
    return false
  }
  let text = ''
  let left = Infinity
  let top = Infinity
  let right = -Infinity
  let bottom = -Infinity
  for (const block of native.blocks) {
    if (!block.text.trim() && !text) {
      continue
    }
    const [x, y, w, h] = block.bounds
    // A matching outer rectangle must not justify fusing two quantities.
    const gap = Math.max(x - right, left - x - w)
    if (text && gap >= h * 0.5 && /\p{Nd}$/u.test(text) && /^\p{Nd}/u.test(block.text)) {
      return false
    }
    left = Math.min(left, x)
    top = Math.min(top, y)
    right = Math.max(right, x + w)
    bottom = Math.max(bottom, y + h)
    text += block.text
    // Bound work on mismatched pages with long sequences of tiny glyphs.
    if (text.length > 1024) {
      return false
    }
    const id = key(text.trim(), left, top)
    const end = lines.get(id)
    if (end && Math.abs(end[0] - right) < 1 && Math.abs(end[1] - bottom) < 1) {
      lines.delete(id)
      text = ''
      left = top = Infinity
      right = bottom = -Infinity
    }
  }
  return !text && lines.size === 0
}
