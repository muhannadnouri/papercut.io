import {
  expect,
  it,
} from 'vitest'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import { mynaPdfPageTextLayer } from './mynaOcr'
import { hasPdfOcrText } from './pdfOcrTextLayer'
import { isPdfOcrPageImprovement } from './recognizePdf'

const geometry = {
  pageIndex: 0,
  width: 200,
  height: 100,
  rotation: 90,
}
const page = {
  index: 0,
  width: 400,
  height: 200,
  rotation: 90,
  lines: [
    {
      id: 2,
      direction: 90,
      source: 'ocr',
      text: 'Scanned note',
      box: { px: [60, 40, 80, 120] },
    },
    {
      id: 7,
      direction: 90,
      source: 'text',
      text: 'Native heading',
      box: { px: [120, 40, 140, 120] },
    },
  ],
  blocks: [{
    order: 1,
    lines: [2],
  }, {
    order: 0,
    lines: [7],
  }],
}
const native: PdfPageTextLayer = {
  schemaVersion: 1,
  pageIndex: 0,
  width: 200,
  height: 100,
  blocks: [{
    order: 0,
    text: 'Native heading\n',
    bounds: [60, 20, 10, 40],
    confidence: null,
  }],
}

it('retains model reading order and native text while mapping rendered pixels to points', () => {
  const layer = mynaPdfPageTextLayer(page, geometry, native)!
  expect(layer.ocr).toMatchObject({
    engine: 'myna',
    textRotation: 90,
  })
  expect(layer.blocks).toEqual([
    {
      order: 0,
      text: 'Native heading\n',
      bounds: [60, 20, 10, 40],
      confidence: null,
    },
    {
      order: 1,
      text: 'Scanned note\n',
      bounds: [30, 20, 10, 40],
      confidence: null,
    },
  ])
  expect(hasPdfOcrText(layer)).toBe(true)
  expect(hasPdfOcrText(native)).toBe(false)
  expect(isPdfOcrPageImprovement(layer, {
    ...native,
    blocks: [{
      ...native.blocks[0],
      text: 'Native heading now longer',
      confidence: 1,
    }],
  })).toBe(false)
})

it('rejects misregistered pages, duplicate lines, mixed directions and invalid coordinates', () => {
  expect(() => mynaPdfPageTextLayer(page, {
    ...geometry,
    pageIndex: 1,
  })).toThrow('geometry')
  expect(() => mynaPdfPageTextLayer(page, {
    ...geometry,
    rotation: 0,
  })).toThrow('geometry')
  expect(() => mynaPdfPageTextLayer({
    ...page,
    width: Infinity,
  }, geometry)).toThrow('geometry')
  expect(() => mynaPdfPageTextLayer({
    ...page,
    blocks: [{
      order: 0,
      lines: [2, 2],
    }],
  }, geometry)).toThrow('reference')
  expect(() => mynaPdfPageTextLayer({
    ...page,
    lines: [
      {
        ...page.lines[0],
        direction: 0,
      }, page.lines[1],
    ],
  }, geometry)).toThrow('mixed text rotations')
  expect(() => mynaPdfPageTextLayer({
    ...page,
    lines: [
      {
        ...page.lines[0],
        box: { px: [-1, 40, 80, 120] },
      }, page.lines[1],
    ],
  }, geometry)).toThrow('outside the source page')
})

it('declines unsafe hybrid replacements and leaves blank pages without OCR', () => {
  expect(() => mynaPdfPageTextLayer(page, geometry, {
    ...native,
    blocks: [],
  })).toThrow('reconcile')
  expect(() => mynaPdfPageTextLayer({
    ...page,
    lines: [
      {
        ...page.lines[0],
        box: page.lines[1].box,
      }, page.lines[1],
    ],
  }, geometry, native)).toThrow('reconcile')
  expect(mynaPdfPageTextLayer({
    ...page,
    blocks: [],
    lines: [],
  }, geometry)).toBeNull()
})
