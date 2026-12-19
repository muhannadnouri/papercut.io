import { OPS } from 'pdfjs-dist/legacy/build/pdf.mjs'
import {
  expect,
  it,
} from 'vitest'
import {
  pdfTextVisibility,
  visiblePdfTextContent,
} from './pdfTextVisibility'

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

it('keeps a short painted run and rejects a PDF.js item containing both paint modes', () => {
  const pdf = {
    fnArray: [OPS.showText, OPS.setTextRenderingMode, OPS.showText],
    argsArray: [[[{ unicode: 'Galley' }]], [3], [[{ unicode: 'hidden' }]]],
  }
  const run = (str: string) => ({
    str,
    dir: 'ltr',
    transform: [1, 0, 0, 1, 0, 0],
    width: 40,
    height: 10,
    fontName: 'font',
    hasEOL: true,
  })
  const content = {
    items: [run('Galley'), run('hidden')],
    styles: {},
    lang: null,
  }
  expect(visiblePdfTextContent(pdf, OPS, content)?.items).toEqual([run('Galley')])
  expect(visiblePdfTextContent(pdf, OPS, {
    ...content,
    items: [run('Galley hidden')],
  })).toBeNull()
  expect(visiblePdfTextContent(pdf, OPS, {
    ...content,
    items: [run('hidden'), run('Galley')],
  })).toBeNull()
})
