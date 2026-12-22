import {
  expect,
  it,
} from 'vitest'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import { regionalTables } from './regionalTables'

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
  const run = (graphics = false) => regionalTables(frame, frame, new Map([[90,page]]), async () => page, graphics)
  return {
    frame,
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
  const {frame, rows, run} = example()
  frame.blocks[0].bounds[1] = 105
  expect(await run()).toBeUndefined()
  frame.blocks[0].bounds[1] = 5
  rows[1][0] = ''
  expect(await run()).toBeUndefined()
})
