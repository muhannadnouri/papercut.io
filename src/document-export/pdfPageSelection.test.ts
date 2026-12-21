import {
  expect,
  it,
} from 'vitest'
import { parseReadingCopyPages } from './pdfPageSelection'

it('accepts deduplicated ranges in source order including Arabic digits', () => {
  expect(parseReadingCopyPages('5, 1–3, ٢، ۴', 5)).toEqual([1, 2, 3, 4, 5])
  for (const invalid of ['', '0', '3-2', '1-6', '1,,2', '1.5', '1;2', '9999999999999999999']) {
    expect(parseReadingCopyPages(invalid, 5)).toBeUndefined()
  }
})
