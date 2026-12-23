import {
  expect,
  it,
} from 'vitest'
import {
  isMynaCorrection,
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

it('protects numbers and whole lines even within the length tolerance', () => {
  const body = 'The river runs between the two hills and continues east to the sea. '.repeat(8)
  const before = body + 'A broken wor�d\nخاتمة\nTable ١٢٣'
  const corrected = body + 'A broken word\nخاتمة\nTable ١٢٣'
  expect(isMynaCorrection(before, corrected)).toBe(true)
  expect(isMynaCorrection(before, corrected.replace('١٢٣', '١٢٤'))).toBe(false)
  expect(isMynaCorrection(before, corrected.replace('خاتمة', 'river'))).toBe(false)
  expect(isMynaCorrection(before, corrected.replaceAll('river', 'brook'))).toBe(false)
  expect(isMynaCorrection(corrected, corrected.slice(1))).toBe(false)
})

it.each(['No', 'لا', 'A B'])('protects repeated intact short answers like %s', answer => {
  const body = 'The river runs between the two hills and continues east to the sea.\n'.repeat(4)
  const before = body + 'Co}:lumn\n' + answer + '\n' + answer
  const corrected = body + 'Column\n' + answer
  expect(isMynaCorrection(before, corrected)).toBe(false)
  expect(isMynaCorrection(before, corrected + '\n' + answer)).toBe(true)
})

it('accepts repaired Arabic references without changing digit order', () => {
  const words = 'هذا النص يحتوي على أرقام الصفحات في الفهرس'
  expect(isMynaCorrection(words + ' ١ ٢ ٣، ٤ ٥ ٦', words + ' ١٢٣، ٤٥٦')).toBe(true)
})

it('distinguishes broken Arabic mappings from shaping and layout controls', () => {
  expect(textDamage('تقرير\tالمبيعات\n\u200f١٢٣\u200c')).toBe(0)
  expect(textDamage('تقرير\u0001المبيعات')).toBeGreaterThanOrEqual(2)
  expect(textDamage('تقرير\uE011المبيعات')).toBeGreaterThanOrEqual(2)
})

it('allows an exact missing-letter repair even for a short Arabic label', () => {
  expect(isMynaCorrection('بي�وت ١٢', 'بيروت ١٢')).toBe(true)
  expect(isMynaCorrection('بي�وت ١٢', 'بيروت ١٣')).toBe(false)
  expect(isMynaCorrection('بي�وت ١٢', 'بيXوت ١٢')).toBe(false)
})
