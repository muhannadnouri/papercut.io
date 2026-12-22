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
      runs.reverse()
      restoreIdentifiers(runs)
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
  return changed
}

// Keep split codes and decimal values together, excluding trailing punctuation.
function restoreIdentifiers(runs: Block[]) {
  for (let i = 0; i < runs.length; i++) {
    if (!/[\p{Script=Latin}\p{Nd}]/u.test(runs[i].text)) {
      continue
    }
    let last = i
    for (let j = i + 1; j < runs.length && /^[\p{Script=Latin}\p{Nd}.,:/+%-]+$/u.test(runs[j].text.trim()); j++) {
      if (/[\p{Script=Latin}\p{Nd}]/u.test(runs[j].text)) {
        last = j
      }
    }
    if (last > i) {
      const group = runs.slice(i, last + 1).reverse()
      for (const [offset, run] of group.entries()) {
        runs[i + offset] = run
      }
      i = last
    }
  }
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
