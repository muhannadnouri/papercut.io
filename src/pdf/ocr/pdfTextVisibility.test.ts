import { OPS } from 'pdfjs-dist/legacy/build/pdf.mjs'
import {
  expect,
  it,
} from 'vitest'
import { pdfTextVisibility } from './pdfTextVisibility'

it('distinguishes suppressed text and restores the enclosing rendering mode', () => {
  expect(pdfTextVisibility({
    fnArray: [OPS.setTextRenderingMode, OPS.showText, OPS.setTextRenderingMode, OPS.showText],
    argsArray: [[3], [[{}]], [7], [[{}]]],
  }, OPS)).toBe('hidden')
  expect(pdfTextVisibility({
    fnArray: [OPS.paintFormXObjectBegin, OPS.setTextRenderingMode, OPS.showText, OPS.paintFormXObjectEnd, OPS.showText],
    argsArray: [[], [3], [[{}]], [], [[{}]]],
  }, OPS)).toBe('mixed')
  expect(pdfTextVisibility({
    fnArray: [OPS.setGState, OPS.showText, OPS.setTextRenderingMode, OPS.showText],
    argsArray: [[[['ca', 0], ['CA', 1]]], [[{}]], [1], [[{}]]],
  }, OPS)).toBe('mixed')
})
