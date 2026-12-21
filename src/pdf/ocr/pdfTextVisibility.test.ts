import { inspectPdfPage } from '../pdfImport'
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

it('keeps a short painted run and rejects a PDF.js item containing both paint modes', async () => {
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
  const inspect = (ops: typeof pdf, items: typeof content.items) => inspectPdfPage({
    getTextContent: async () => ({
      ...content,
      items,
    }),
    getOperatorList: async () => ops,
  } as unknown as Parameters<typeof inspectPdfPage>[0], OPS)
  expect((await inspect(pdf, content.items)).content?.items).toEqual([run('Galley')])
  expect((await inspect(pdf, [run('Galley hidden')])).content).toBeNull()
  const hidden = await inspect({
    fnArray: pdf.fnArray.slice(1),
    argsArray: pdf.argsArray.slice(1),
  }, [run('hidden')])
  expect(hidden.visibility).toBe('hidden')
  expect(hidden.content?.items).toEqual([run('hidden')])
  expect(visiblePdfTextContent(pdf, OPS, {
    ...content,
    items: [run('Galley hidden')],
  })).toBeNull()
  expect(visiblePdfTextContent(pdf, OPS, {
    ...content,
    items: [run('hidden'), run('Galley')],
  })).toBeNull()
})
