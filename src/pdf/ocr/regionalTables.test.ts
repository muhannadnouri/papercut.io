import {
  expect,
  it,
  vi,
} from 'vitest'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  canRecoverRegions,
  hasNonGridGraphics,
  regionalTables,
} from './regionalTables'

function example() {
  const rows = [['المدينة','السعر'],['جدة','٢٫٢٥'],['عدن','٠٫٠٠']]
  const page: PdfPageTextLayer = {
    schemaVersion: 2,
    width: 300,
    height: 300,
    pageIndex: 0,
    blocks: rows.flat().map((text, order) => ({
      text: text + '\n',
      order,
      bounds: [150 - order%2*60, 60 + Math.floor(order/2)*25, 40, 12],
      confidence: null,
    })),
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
      readingLayout: [{
        kind: 'table',
        value: {
          rows,
          headers: 1,
        },
      }],
    },
  }
  const frame: PdfPageTextLayer = {
    ...page,
    blocks: [{
      ...page.blocks[0],
      text: 'تقرير\n',
      bounds: [50,5,50,12],
    }],
    ocr: {
      ...page.ocr!,
      readingLayout: [{
        kind: 'pagePreview',
        value: { art: true },
      }],
    },
  }
  const read = vi.fn(async () => page)
  const run = (graphics = false) => regionalTables(frame, frame, new Map([[90, page]]), read, graphics)
  return {
    frame,
    read,
    page,
    rows,
    run,
  }
}

it('keeps Arabic logical order, decimal marks and artwork while mapping rotated cells', async () => {
  const {run} = example()
  const result = await run()
  expect(result?.ocr?.blockRotations).toEqual([0,90,90,90,90,90,90])
  expect(result?.blocks[4]).toMatchObject({
    text: '٢٫٢٥\n',
    bounds: [203,90,12,40],
  })
  expect(result?.ocr?.readingLayout?.[0].value).toMatchObject({ art: false })
  expect((await run(true))?.ocr?.readingLayout?.[0].value).toMatchObject({ art: true })
})

it('declines overprinted notes and sparse merged grids', async () => {
  const {frame, rows, run, read} = example()
  frame.blocks[0].bounds[1] = 105
  expect(await run()).toBeUndefined()
  expect(read).not.toHaveBeenCalled()
  frame.blocks[0].bounds[1] = 5
  rows[1][0] = ''
  expect(await run()).toBeUndefined()
})

it('requires an exact replay of a native import or older Myna page before regional repair', () => {
  const {frame} = example()
  const native = {
    ...frame,
    ocr: undefined,
  }
  const old = structuredClone(frame)
  delete old.ocr!.readingLayout
  expect(canRecoverRegions(old, native, frame)).toBe(true)
  expect(canRecoverRegions(native, native, frame)).toBe(true)
  expect(canRecoverRegions({
    ...old,
    structure: { table: 1 },
  }, native, frame)).toBe(false)
  old.blocks[0].text = 'تصحيح\n'
  expect(canRecoverRegions(old, native, frame)).toBe(false)
  expect(canRecoverRegions({
    ...old,
    ocr: undefined,
  }, native, frame)).toBe(false)
  old.blocks = []
  expect(canRecoverRegions(old, native, frame)).toBe(false)
})

it('distinguishes repeated rectangular cell outlines from unknown artwork', () => {
  const ops = {
    constructPath: 1,
    endPath: 2,
    shadingFill: 3,
    stroke: 4,
    fill: 5,
  }
  const rows = [0, 20, 40].flatMap(y => [0, 30].map(x => [
    ops.stroke,
    [new Float32Array([0, x, y, 1, x+30, y, 1, x+30, y+20, 1, x, y+20, 4])],
  ]))
  const list = {
    fnArray: rows.map(() => ops.constructPath),
    argsArray: rows,
  }
  expect(hasNonGridGraphics(list, ops)).toBe(false)
  const detached = [ops.stroke, [new Float32Array([0, 200, 100, 1, 230, 100, 1, 230, 120, 1, 200, 120, 4])]]
  expect(hasNonGridGraphics({
    fnArray: [...list.fnArray, ops.constructPath],
    argsArray: [...rows, detached],
  }, ops)).toBe(true)
  list.argsArray[0][1] = [new Float32Array([0, 0, 1])]
  expect(hasNonGridGraphics(list, ops)).toBe(true)
})

it('refreshes a prior regional preview only when all rotated source runs still match', async () => {
  const {run, frame} = example()
  const current = (await run(true))!
  const prior = structuredClone(current)
  prior.ocr!.layoutVersion = 99
  prior.structure = {table: 1}
  expect(canRecoverRegions(prior, frame, frame, current)).toBe(true)
  prior.blocks[1].text = 'تعديل\n'
  expect(canRecoverRegions(prior, frame, frame, current)).toBe(false)
})

it('skips a raster pass when a replacement glyph prevents exact verification', async () => {
  const { page, run, read } = example()
  page.blocks[2].text = 'ع\uFFFDن\n'
  expect(await run()).toBeUndefined()
  expect(read).not.toHaveBeenCalled()
})
