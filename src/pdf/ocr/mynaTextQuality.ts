import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

// PDF.js splits runs even inside a word. Only explicit line endings separate runs.
export function pageText(layer: Pick<PdfPageTextLayer, 'blocks'>) {
  return layer.blocks.map(block => block.text).join('').normalize('NFC')
}

/** One strong signal or two weaker ones justify comparing a second reading.
 * This is evidence of damaged text, not a confidence score or a review flag. */
export function textDamage(text: string): number {
  let damage = 0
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
