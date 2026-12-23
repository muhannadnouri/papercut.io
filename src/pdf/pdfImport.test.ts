import {
  describe,
  expect,
  it,
} from 'vitest'
import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  assertPdfPageCount,
  pageTextLayer,
  pdfThumbnailSize,
} from './pdfImport'

describe('assertPdfPageCount', () => {
  it('accepts the documented limit and rejects larger PDFs', () => {
    expect(() => assertPdfPageCount(2_000)).not.toThrow()
    expect(() => assertPdfPageCount(2_001)).toThrow(
      'PDF exceeds the 2000-page import limit',
    )
  })
})

describe('pageTextLayer', () => {
  it('preserves item order, line boundaries, and finite page coordinates', () => {
    const content = {
      items: [
        {
          str: 'Inline',
          dir: 'ltr',
          transform: [1, 0, 0, 12, 10, 30],
          width: 35,
          height: 12,
          fontName: 'f1',
          hasEOL: false,
        },
        {
          str: ' formatting',
          dir: 'ltr',
          transform: [1, 0, 0, 12, 45, 30],
          width: 60,
          height: 12,
          fontName: 'f2',
          hasEOL: true,
        },
      ],
      styles: {},
      lang: null,
    } as unknown as TextContent

    const layer = pageTextLayer(
      (_viewport, item) => item,
      content,
      2,
      612,
      792,
      [1, 0, 0, 1, 0, 0],
    )

    expect(layer.pageIndex).toBe(2)
    expect(layer.blocks.map((block) => block.text).join('')).toBe('Inline formatting\n')
    expect(layer.blocks[0]).toMatchObject({
      bounds: [10, 18, 35, 12],
      order: 0,
    })
  })

  it('separates distant cells in either order without splitting adjacent runs', () => {
    const items = [textItem('بيروت', 380), textItem('AB-', 180), textItem('704', 240),
      textItem('١٢', 20), {
        ...textItem('Next', 220),
        hasEOL: true,
      }, textItem('End', 400)]
    const layer = pageTextLayer((_viewport, item) => item, {
      items,
      styles: {},
      lang: null,
    } as TextContent,
    0, 612, 792, [1, 0, 0, 1, 0, 0])
    expect(layer.blocks.map(b => b.text).join('')).toBe('بيروت\nAB-704\n١٢\nNext\nEnd')
  })

  it('records UTF-8 emphasis and raised native note numbers', () => {
    const content = {
      items: [
        {
          ...textItem('Résumé', 10),
          width: 60,
        },
        {
          ...textItem(' ', 70),
          width: 2,
        },
        {
          ...textItem('7', 72),
          transform: [1, 0, 0, 6, 72, 25],
          width: 4,
          height: 6,
          fontName: 'f2',
        },
      ],
      styles: {},
      lang: null,
    } as unknown as TextContent
    const fonts = {
      has: () => true,
      get: (id: string) => ({ name: id === 'f1' ? 'Example-BoldItalic' : 'Example' }),
    }
    const page = { commonObjs: fonts } as unknown as Parameters<typeof pageTextLayer>[6]
    const layer = pageTextLayer((_viewport, item) => item, content, 0, 612, 792, [1, 0, 0, 1, 0, 0], page)
    expect(layer.blocks[0].styles).toEqual([{
      start: 0,
      end: 8,
      flags: 3,
    }])
    expect(layer.blocks[2].styles).toEqual([{
      start: 0,
      end: 1,
      flags: 4,
    }])
  })

  it('preserves multilingual text without normalization or reordering', () => {
    const content = {
      items: [
        textItem('العَرَبِيَّة', 10),
        textItem(' हिन्दी', 80),
        textItem(' 简体中文', 140),
      ],
      styles: {},
      lang: null,
    } as unknown as TextContent

    const layer = pageTextLayer(
      (_viewport, item) => item,
      content,
      0,
      612,
      792,
      [1, 0, 0, 1, 0, 0],
    )

    expect(layer.blocks.map((block) => block.text).join('')).toBe('العَرَبِيَّة हिन्दी 简体中文')
  })
})

describe('pdfThumbnailSize', () => {
  it('bounds large pages without upscaling small pages', () => {
    expect(pdfThumbnailSize(1_200, 1_800)).toEqual({
      width: 480,
      height: 720,
      scale: 0.4,
    })
    expect(pdfThumbnailSize(240, 360)).toEqual({
      width: 240,
      height: 360,
      scale: 1,
    })
  })
})

function textItem(str: string, x: number) {
  return {
    str,
    dir: 'ltr',
    transform: [1, 0, 0, 12, x, 30],
    width: 60,
    height: 12,
    fontName: 'f1',
    hasEOL: false,
  }
}

it('keeps separate Latin word and space items together in visual Arabic', () => {
  const items = ['New', ' ', ' ', 'York', ' ', 'ﻡ', 'ﻼ', 'ﺳ'].map((str, i) => ({
    ...textItem(str, i * 10),
    width: 10,
    hasEOL: i === 7,
  }))
  const layer = pageTextLayer((_v, item) => item, { items, styles: {}, lang: null } as TextContent,
    0, 612, 792, [])
  expect(layer.blocks.map(b => b.text).join('')).toBe('سلام New  York\n')
})

it('repairs visual Arabic by cell while retaining boxes, style bytes and numeric order', () => {
  const items = ['١', '٢', ' ', 'AB', '-', '704', ' ', 'ﻡ', 'ﻼ', 'ﺳ'].map((str, i) => ({
    ...textItem(str, i * 10),
    width: 10,
    hasEOL: i === 9,
  }))
  const page = {
    commonObjs: {
      has: () => true,
      get: () => ({ bold: true }),
    },
  } as unknown as Parameters<typeof pageTextLayer>[6]
  const layer = pageTextLayer((_v, item) => item, {
    items,
    styles: {},
    lang: null,
  } as TextContent,
  0, 612, 792, [], page)
  expect(layer.schemaVersion).toBe(2)
  expect(layer.blocks.map(b => b.text).join('')).toBe('سلام AB-704 ١٢\n')
  expect(layer.blocks[1]).toMatchObject({
    order: 1,
    bounds: [80, 18, 10, 12],
    styles: [{
      start: 0,
      end: 4,
      flags: 1,
    }],
  })
})

it('leaves logical Arabic, complete words and ambiguous marks in source order', () => {
  for (const texts of [['ﺳ', 'ﻼ', 'ﻡ'], ['ﻡﻼﺳ'], ['ﻡ', 'َ', 'ﻼ', 'ﺳ']]) {
    const items = texts.map((text, i) => textItem(text, texts[0] === 'ﺳ' ? 40 - i * 10 : i * 10))
    const layer = pageTextLayer((_v, item) => item, {
      items,
      styles: {},
      lang: null,
    } as TextContent, 0, 612, 792, [])
    expect(layer.blocks.map(b => b.text)).toEqual(texts)
    expect(layer.schemaVersion).toBe(1)
  }
})

it('preserves positional indices without creating phantom rows from empty font glyphs', () => {
  const items = [{
    ...textItem('\0', 30),
    width: 0,
    hasEOL: true,
  }, textItem('عدن', 30)]
  const layer = pageTextLayer((_v, item) => item, {
    items,
    styles: {},
    lang: null,
  } as TextContent, 0, 612, 792, [])
  expect(layer.blocks.map(b => b.text)).toEqual(['\n', 'عدن'])
  expect(layer.blocks[1].order).toBe(1)
})

it('anchors a detached Arabic vowel only at a unique final letter and retains style bytes', () => {
  const mark = {
    ...textItem(' ً', 30),
    width: 0,
    hasEOL: true,
  }
  const base = textItem('كتابا', 30)
  const page = {
    commonObjs: {
      has: () => true,
      get: () => ({ bold: true }),
    },
  } as unknown as Parameters<typeof pageTextLayer>[6]
  const read = (items: typeof base[]) => pageTextLayer((_v, item) => item, {
    items,
    styles: {},
    lang: null,
  } as TextContent, 0, 612, 792, [], page)
  const layer = read([mark, base])
  expect(layer.schemaVersion).toBe(2)
  expect(layer.blocks[0].text).toBe('\n')
  expect(layer.blocks[0].styles).toBeUndefined()
  expect(layer.blocks[1]).toMatchObject({
    text: 'كتاباً',
    order: 1,
    bounds: [30, 18, 60, 12],
    styles: [{
      start: 0,
      end: 12,
      flags: 1,
    }],
  })
  expect(read([base, mark]).blocks[0].text).toBe('كتاباً')
  for (const items of [[base, mark, base], [mark, textItem('١٢', 30)], [mark, textItem('بعيد', 130)]]) {
    expect(read(items).schemaVersion).toBe(1)
  }
})

it.each(['١٢٫٥٠', '۱۲٬۳۴۵', '-12.50', '−١٢٫٥٪', '+۴۵%', 'AB-704'])('keeps the positioned value %s intact', value => {
  const items = [...value, ' ', 'ﻡ', 'ﻼ', 'ﺳ'].map((text, i) => ({
    ...textItem(text, i * 10),
    width: 10,
  }))
  const layer = pageTextLayer((_v, item) => item, { items } as TextContent, 0, 612, 792, [])
  expect(layer.blocks.map(b => b.text).join('')).toBe('سلام ' + value)
})
