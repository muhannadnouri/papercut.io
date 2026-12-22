import {
  expect,
  it,
} from 'vitest'
import { annotationLines } from './regionalAnnotations'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

it('keeps only complete stamp readings inside their displayed annotation', () => {
  const ops = {
    beginAnnotation: 1,
    showText: 2,
    endAnnotation: 3,
    showSpacedText: 4,
    nextLineShowText: 5,
    nextLineSetSpacingShowText: 6,
  }
  const viewport = { convertToViewportPoint: (x: number, y: number) => [x, 300 - y] }
  const list = {
    fnArray: [1, 2, 3],
    argsArray: [['stamp', [10, 200, 100, 230]], [[{ unicode: 'NOT ' }, 30, { unicode: 'APPROVED' }]], []],
  }
  const page: PdfPageTextLayer = {
    schemaVersion: 2,
    pageIndex: 0,
    width: 300,
    height: 300,
    blocks: [{
      text: 'NOT APPROVED\n',
      bounds: [16, 75, 80, 20],
      order: 0,
      confidence: null,
    }],
  }
  expect(annotationLines(list, ops, viewport, page)).toEqual(page.blocks)
  page.blocks[0].bounds[1] = 150
  expect(annotationLines(list, ops, viewport, page)).toBeUndefined()
  page.blocks[0].bounds[1] = 75
  page.blocks[0].text = 'APPROVED\n'
  expect(annotationLines(list, ops, viewport, page)).toBeUndefined()
})
