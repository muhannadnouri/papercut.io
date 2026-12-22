import {
  expect,
  it,
} from 'vitest'
import {
  pageText,
  textDamage,
} from './mynaTextQuality'

it.each([
  'Two bad glyphs in a doc�ment and a sou�ce.',
  'A damaged co}:lumn in the text.',
  'Several lVIissing and lVIisread letters.',
  'Moving u p and o n through the hills.',
  'Entries 1 2 3, 4 5 6 and 789.',
  'الفهرس ١ ٢ ٣، ٤ ٥ ٦',
  'An inter\nအ\nruption here.',
  'A B00K on the shelf.',
])('detects damage in %s', text => {
  expect(textDamage(text)).toBeGreaterThanOrEqual(2)
})

it.each([
  'A. B. Jones — I N D E X — 1 000 000',
  'y = x a b + 1 2 3',
  'H2O and CO2, ISBN 978-1-2345-6789-0',
  'قَالَ الكاتب: «مرحبًا بالعالم» (PDF 2026) ١٢٣',
  'English\nفي\ncontext and an English–العربية glossary',
  'A. Smith, 1 2 3',
  'A well-known name, O’Connor, and Ḥusayn.',
])('leaves ordinary notation alone in %s', text => {
  expect(textDamage(text)).toBeLessThan(2)
})

it('joins positioned PDF runs without manufacturing spaces', () => {
  const blocks = ['te', 'x', 't\n', 'نص'].map(text => ({ text }))
  expect(pageText({ blocks } as Parameters<typeof pageText>[0])).toBe('text\nنص')
})
