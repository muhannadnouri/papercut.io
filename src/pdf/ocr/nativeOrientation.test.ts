// @vitest-environment jsdom
import {
  pdfOcrDisplayRanges,
  pdfOcrSourcePoint,
  renderPdfOcrTextLayer,
} from './pdfOcrTextLayer'
import {
  expect,
  it,
  vi,
} from 'vitest'
import {
  nativeTextTurn,
  mixedBaselines,
  restoreDisplayBoxes,
  verifiesRotationRepair,
} from './nativeOrientation'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

const upright = [1, 0, 0, -1, 0, 300]
const clockwise = [0, 1, 1, 0, 0, 0]
function content(...directions: number[][]) {
  return {
    items: directions.map(transform => ({
      str: 'عدن',
      transform,
    })),
  } as Parameters<typeof nativeTextTurn>[0]
}

it('measures the visible baseline and leaves mixed and already corrected pages alone', () => {
  expect(nativeTextTurn(content([10, 0]), clockwise)).toBe(90)
  expect(nativeTextTurn(content([-10, 0]), upright)).toBe(180)
  expect(nativeTextTurn(content([0, 10]), upright)).toBe(270)
  expect(nativeTextTurn(content([0, 10]), clockwise)).toBe(0)
  expect(nativeTextTurn(content([0, 10], [10, 0]), upright)).toBe(0)
  expect(nativeTextTurn(content([3, 10]), upright)).toBe(0)
  expect(nativeTextTurn(content(), clockwise)).toBe(0)
})

function layer(): PdfPageTextLayer {
  return {
    schemaVersion: 1,
    pageIndex: 0,
    width: 200,
    height: 300,
    blocks: [{
      text: 'عدن ٢١',
      confidence: null,
      order: 0,
      bounds: [15, 25, 80, 12],
    }],
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
      readingLayout: [{kind:'table'}],
    },
  }
}

it('maps selection boxes into the display viewport without changing logical text or source offsets', () => {
  const original = layer()
  for (const [turn, bounds] of [
    [90, [263,15,12,80]],
    [180,[105,263,80,12]],
    [270,[25,105,12,80]],
  ] as const) {
    const result = restoreDisplayBoxes(original, turn)
    expect(result.blocks[0]).toEqual({
      ...original.blocks[0],
      bounds,
    })
    expect(result.width).toBe(turn === 180 ? 200 : 300)
    expect(result.height).toBe(turn === 180 ? 300 : 200)
    expect(result.ocr?.textRotation).toBe(turn)
    expect(restoreDisplayBoxes(result, turn === 90 ? 270 : turn === 180 ? 180 : 90)).toEqual(original)
  }
  original.ocr!.textRotation = 270
  expect(restoreDisplayBoxes(original,90).ocr?.textRotation).toBe(0)
})

it('repairs only reproducible flagged rotation failures and protects edits and existing tables',async()=>{
  const old=layer()
  old.ocr!.readingLayout=[]
  old.ocr!.needsReview=true
  old.ocr!.layoutVersion=15
  old.blocks[0].text+=' noise'
  const replay=vi.fn(async()=>structuredClone(old))
  expect(await verifiesRotationRepair(old,layer(),layer(),replay)).toBe(true)
  const edited=structuredClone(old)
  edited.blocks[0].text='عدن ٢٢'
  expect(await verifiesRotationRepair(edited,layer(),layer(),replay)).toBe(false)
  old.structure={table:1}
  expect(await verifiesRotationRepair(old,layer(),layer(),replay)).toBe(false)
  expect(replay).toHaveBeenCalledTimes(2)
})

it('maps Arabic selection and highlight offsets through a rotated overlay', () => {
  const context = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  try {
    const page = document.createElement('div')
    const overlay = renderPdfOcrTextLayer(page, page, restoreDisplayBoxes(layer(), 90))!
    const span = overlay.querySelector('span')!
    expect(span.style.transform).toContain('rotate(90deg)')
    expect(span.style.left).toBe('275px')
    expect(span.style.top).toBe('15px')
    expect(pdfOcrSourcePoint(span, 4)).toMatchObject({
      blockOrder: 0,
      offset: 4,
    })
    const [range] = pdfOcrDisplayRanges(overlay, 0, 4, 6)
    expect(range.node.textContent?.slice(range.start,range.end)).toBe('٢١')
  } finally {
    context.mockRestore()
  }
})

it('verifies the original native import before replacing sideways Arabic runs', async () => {
  const original = layer()
  delete original.ocr
  original.blocks[0].text = '٢١ ندع'
  const replay = vi.fn(async () => original)
  expect(await verifiesRotationRepair(original, layer(), layer(), replay)).toBe(true)
  const edited = structuredClone(original)
  edited.blocks[0].text = '٢٢ ندع'
  expect(await verifiesRotationRepair(edited, layer(), layer(), replay)).toBe(false)
  original.blocks[0].confidence = 0.9
  expect(await verifiesRotationRepair(original, layer(), layer(), replay)).toBe(false)
})

it('keeps Arabic EOLs with their region and declines marginal labels and skew', () => {
  const side = [0, 10]
  const page = content([10, 0], ...Array(8).fill(side))
  Object.assign(page.items[3], {
    str: '',
    hasEOL: true,
  })
  Object.assign(page.items[5], { str: ' ' })
  expect(mixedBaselines(page, upright)?.groups.get(270)?.items).toEqual(page.items.slice(1))
  expect(mixedBaselines(content([10, 0], side), upright)).toBeUndefined()
  expect(mixedBaselines(content([3, 10], ...Array(8).fill(side)), upright)).toBeUndefined()
})

it('keeps the upright heading and rotated Arabic selection in one overlay', () => {
  const context = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  try {
    const page = document.createElement('div')
    const mixed = layer()
    mixed.ocr!.blockRotations = [0,270]
    mixed.blocks.push({
      ...mixed.blocks[0],
      text: 'عدن ٢١\n',
      bounds: [40,60,12,80],
      order: 1,
    })
    mixed.blocks[0].text = 'Heading\n'
    const overlay = renderPdfOcrTextLayer(page, page, mixed)!
    const [heading, arabic] = overlay.querySelectorAll('span')
    expect(heading.style.transform).toContain('rotate(0deg)')
    expect(arabic.style.transform).toContain('rotate(270deg)')
    expect(pdfOcrSourcePoint(arabic, 4)?.blockOrder).toBe(1)
    expect(pdfOcrDisplayRanges(overlay, 1, 4, 6)[0].node).toBe(arabic)
  } finally {
    context.mockRestore()
  }
})
