import {
  describe,
  expect,
  it,
} from 'vitest'
import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  finalizedPdfTextStatus,
  hasPdfPageImages,
  pdfImageRegions,
  hasUsableNativePdfText,
  hasUsablePdfText,
} from './pdfOcrReadiness'

describe('PDF OCR readiness', () => {
  it('keeps prose native while identifying image-backed missing text', () => {
    expect(hasUsableNativePdfText(textContent(
      'Papercut preserves this complete native sentence for reading and search.',
    ))).toBe(true)
    expect(hasUsableNativePdfText(textContent('IV'))).toBe(false)
    expect(hasUsablePdfText('x x')).toBe(false)

    const operations = imageOperations()
    expect(hasPdfPageImages([operations.paintImageXObject], operations)).toBe(true)
    expect(hasPdfPageImages([1, 2, 3], operations)).toBe(false)
  })

  it('recovers positioned image rectangles and restores graphics state', () => {
    const ops = {
      ...imageOperations(),
      save: 1,
      restore: 2,
      transform: 3,
      paintFormXObjectBegin: 4,
      paintFormXObjectEnd: 5,
    }
    const transform = (a: number[], b: number[]) => [
      a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1],
      a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3],
      a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5],
    ]
    const list = {
      fnArray: [ops.save, ops.transform, ops.paintImageXObject, ops.restore, ops.paintImageXObject],
      argsArray: [[], [20, 0, 0, 30, 10, 40], [], [], []],
    }
    expect(pdfImageRegions(list, ops, transform, {
      transform: [1, 0, 0, -1, 0, 100],
      width: 100,
      height: 100,
    })).toEqual([[10, 30, 20, 30]])
  })

  it('distinguishes reconstruction specks, thin artwork and unknown image coverage', () => {
    const ops = {
      ...imageOperations(),
      save: 1,
      restore: 2,
      transform: 3,
      paintFormXObjectBegin: 4,
      paintFormXObjectEnd: 5,
    }
    const regions = (matrix: number[], ...paint: number[]) => pdfImageRegions({
      fnArray: [ops.transform, ...paint],
      argsArray: [matrix],
    }, ops, (_, b) => b, {
      transform: [1, 0, 0, 1, 0, 0],
      width: 100,
      height: 100,
    })
    const tiny = [3, 0, 0, 2, 4, 7]
    const thin = [40, 0, 0, 2, 4, 7]
    expect(regions(tiny, ops.paintImageMaskXObject, ops.paintInlineImageXObject)).toEqual([])
    expect(regions(thin, ops.paintImageXObject)).toEqual([[4, 7, 40, 2]])
    expect(regions([-2, 0, 0, 8, 90, 5], ops.paintImageMaskXObject)).toEqual([[88, 5, 2, 8]])
    expect(regions(tiny, ops.paintImageXObject, ops.paintImageMaskXObjectGroup)).toBeNull()
    expect(regions(thin, ops.paintImageXObjectRepeat)).toBeNull()
    expect(regions([NaN], ops.paintImageXObject)).toBeNull()
    expect(regions(thin, ...Array(17).fill(ops.paintImageXObject))).toBeNull()
  })

  it('requires OCR only when the document has no usable text', () => {
    expect(finalizedPdfTextStatus(true, false)).toBe('ready')
    expect(finalizedPdfTextStatus(true, true)).toBe('recognition-available')
    expect(finalizedPdfTextStatus(false, true)).toBe('recognition-required')
    expect(finalizedPdfTextStatus(false, false)).toBe('recognition-required')
  })
})

function textContent(text: string): TextContent {
  return {
    items: [{ str: text }],
    styles: {},
    lang: null,
  } as unknown as TextContent
}

function imageOperations() {
  return {
    paintImageMaskXObject: 10,
    paintImageMaskXObjectGroup: 11,
    paintImageMaskXObjectRepeat: 12,
    paintImageXObject: 13,
    paintImageXObjectRepeat: 14,
    paintInlineImageXObject: 15,
    paintInlineImageXObjectGroup: 16,
  }
}
