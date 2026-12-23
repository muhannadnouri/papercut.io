import type { PdfPageTextLayer } from '../uploads/DocumentUploads'

type Block = PdfPageTextLayer['blocks'][number]
const shapedLetter = /^[\uFB50-\uFDFF\uFE70-\uFEFC]$/u

/** Some producers paint Arabic one shaped glyph at a time from left to right.
 * PDF.js already resolves bidi inside each item. Reverse only the sequence
 * of positioned items, never the characters inside a word or identifier. */
export function restoreNativeArabic(blocks: Block[], encoder: TextEncoder) {
  let changed = false
  let start = 0
  for (let i = 0; i < blocks.length; i++) {
    const end = blocks[i].text.endsWith('\n')
    if (!end && i + 1 < blocks.length) {
      continue
    }
    const stop = end && blocks[i].text === '\n' ? i : i + 1
    const runs = blocks.slice(start, stop)
    if (isVisualArabic(runs)) {
      const terminated = runs.at(-1)!.text.endsWith('\n')
      if (!restoreIdentifiers(runs)) {
        start = i + 1
        continue
      }
      for (const [offset, run] of runs.entries()) {
        const text = run.text.replace(/\n$/, '')
        run.text = shapedLetter.test(text) ? text.normalize('NFKC') : text
        // Native emphasis covers the entire item. A lam-alef ligature
        // expands into two letters, so its UTF-8 byte range changes.
        if (run.styles) {
          run.styles[0].end = encoder.encode(run.text).length
        }
        run.order = start + offset
        blocks[run.order] = run
      }
      if (terminated) {
        blocks[stop - 1].text += '\n'
      }
      changed = true
    }
    start = i + 1
  }
  return attachArabicMarks(blocks, encoder) || changed
}

/** A separately painted vowel can precede its word across a PDF.js EOL.
 * Only the left edge of an RTL run identifies its final letter reliably.
 * Keep the original line break and item indices for selection. */
function attachArabicMarks(blocks: Block[], encoder: TextEncoder) {
  let changed = false
  for (const [i, mark] of blocks.entries()) {
    const [x, y, width, height] = mark.bounds
    const value = mark.text.trim()
    if (width !== 0 || !/^[\u064B-\u065F\u0670]+$/u.test(value)) {
      continue
    }
    const candidates = [blocks[i - 1], blocks[i + 1]].filter(run => {
      if (!run || !/(?=\p{L})\p{Script=Arabic}\p{M}*$/u.test(run.text.trimEnd())) {
        return false
      }
      const [left, top, w, h] = run.bounds
      return w > 0 && Math.abs(left - x) <= 1 && Math.abs(top - y) < Math.min(h, height) / 2
    })
    if (candidates.length !== 1) {
      continue
    }
    const base = candidates[0]
    const word = base.text.trimEnd()
    base.text = word + value + base.text.slice(word.length)
    if (base.styles?.length) {
      base.styles[0].end = encoder.encode(base.text.replace(/\n$/, '')).length
    }
    mark.text = mark.text.endsWith('\n') ? '\n' : ''
    delete mark.styles
    changed = true
  }
  return changed
}

// Reverse whole tokens, never the positioned digits within a quantity.
// A mixed token that would change its value leaves the line in source order.
function restoreIdentifiers(runs: Block[]) {
  const groups: Block[][] = []
  const part = (b: Block) => /^[\p{Script=Latin}\p{Nd}\p{Bidi_Control}.,٫٬:/+%٪−-]+$/u.test(b.text.trimEnd())
  // PDF.js emits standalone spaces. Join Latin words across those spaces
  // without binding separate numeric references to a neighbouring identifier.
  const latin = (b: Block) => /\p{Script=Latin}/u.test(b.text) && part(b)
  for (let i = 0; i < runs.length; i++) {
    const run = runs[i]
    const previous = groups.at(-1)
    if (previous && latin(previous.at(-1)!) && !run.text.trim()) {
      let next = i + 1
      while (next < runs.length && !runs[next].text.trim()) {
        next++
      }
      if (next < runs.length && latin(runs[next])) {
        while (i < next) {
          previous.push(runs[i++])
        }
        previous.push(runs[next])
        continue
      }
    }
    if (previous && part(previous[0]) && part(run)) {
      previous.push(run)
    } else {
      groups.push([run])
    }
  }
  const restored = groups.reverse().flat()
  const values = (blocks: Block[]) => numericReferences(blocks.map(b => b.text.replace(/\n$/, '')).join(''))
  if (values(runs).sort().join('|') !== values(restored).sort().join('|')) {
    return false
  }
  for (const [index, block] of restored.entries()) {
    runs[index] = block
  }
  return true
}

function isVisualArabic(runs: Block[]) {
  let shaped = 0
  let previous = -Infinity
  for (const { text, bounds: [x, y, , height] } of runs) {
    const token = text.trim()
    if (!token) {
      continue
    }
    const [, top, , h] = runs[0].bounds
    if (y >= top + h || top >= y + height || x < previous || /[\p{Cc}\p{M}\uFFFD\p{Co}]/u.test(token)) {
      return false
    }
    previous = x
    if (shapedLetter.test(token)) {
      shaped++
    }
  }
  return shaped >= 2 && runs[0].bounds[0] < previous
}

export const brokenGlyph = /[^\P{Cc}\t\r\n]|\p{Co}|\uFFFD/u

/** A missing font map can emit control or private-use glyphs instead of
 * letters. Allow ordinary layout whitespace and bidi formatting marks. */
export function hasBrokenArabicMapping(text: string) {
  return /\p{Script=Arabic}/u.test(text) && brokenGlyph.test(text)
}

// Match within one line. Keep the sign on either side of an amount and
// preserve spaces in identifiers such as "XY - ١٢".
const identifier = /\b\p{Script=Latin}+(?: *[-/] *)?/u
const amount = /(?:[+−-] *)?\p{Nd}+(?:[.,٫٬]\p{Nd}+)*/u
const suffix = /(?: *[%٪]|\p{Script=Latin}+)?(?: *[+−-](?! *\p{Nd}))?/u
const reference = new RegExp('(?:' + identifier.source + ')?' + amount.source + suffix.source, 'gu')

export function numericReferences(text: string) {
  // A directional mark can sit between a sign and its digits in PDF.js.
  return text.replace(/\p{Bidi_Control}/gu, '').match(reference) ?? []
}
