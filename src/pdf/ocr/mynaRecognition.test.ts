// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { createNativeMynaPdfOcrEngine } from './mynaOcr'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const ipc = vi.mocked(invoke)
const engine = createNativeMynaPdfOcrEngine()
const render = vi.fn(() => ({ promise: Promise.resolve() }))
const page = {
  render,
  getViewport: () => ({
    width: 400,
    height: 600,
  }),
} as unknown as Parameters<typeof engine.recognize>[0]

function layer(text: string): PdfPageTextLayer {
  return {
    schemaVersion: 2,
    pageIndex: 0,
    width: 400,
    height: 600,
    blocks: [{
      text,
      confidence: null,
      bounds: [0, 10, 100, 10],
      order: 0,
    }],
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
      readingLayout: [{ kind: 'figure' }],
    },
  }
}

const text = 'The old clock stands in the square by the river. رقم الصفحة ١٢٣'
const hybrid = layer(text + ' Co}:lumn')
const corrected = layer(text + ' Column')
const native = {
  ...hybrid,
  ocr: undefined,
}

beforeEach(() => {
  ipc.mockReset().mockResolvedValueOnce(hybrid)
  render.mockClear()
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue('data:image/png;base64,abc')
})
afterEach(() => vi.restoreAllMocks())

it('compares filtered visible text without re-rendering or losing artwork', async () => {
  ipc.mockResolvedValueOnce(corrected)
  const regions: Array<[number, number, number, number]> = [[1, 2, 30, 40]]
  const result = await engine.recognize(page, 0, undefined, native, 'visible', true, regions)
  expect(result).toBe(corrected)
  expect(render).toHaveBeenCalledOnce()
  expect(ipc.mock.calls[0][1]).toMatchObject({
    page: {
      native,
      visibility: 'visible',
    },
  })
  expect(ipc.mock.calls[1][1]).toMatchObject({
    page: {
      native: {
        blocks: [],
        width: 400,
        height: 600,
      },
      png: 'abc',
      visibility: 'none',
      hasNativeImages: true,
      imageRegions: regions,
    },
  })
})

it('avoids a second pass on clean Arabic text and pages with no usable native runs', async () => {
  const clean = layer('هذا نص عربي واضح مع التشكيل والإشارات إلى المراجع ١٢٣')
  ipc.mockReset().mockResolvedValueOnce(clean).mockResolvedValue(hybrid)
  await engine.recognize(page, 0, undefined, {
    ...clean,
    ocr: undefined,
  }, 'visible')
  await engine.recognize(page, 0, undefined, undefined, 'hidden')
  await engine.recognize(page, 0, undefined, undefined, 'none')
  expect(ipc).toHaveBeenCalledTimes(3)
})

it.each([null, hybrid, layer('short'), {
  ...corrected,
  ocr: {
    ...corrected.ocr!,
    needsReview: true,
  },
}, {
  ...corrected,
  ocr: {
    ...corrected.ocr!,
    readingLayout: [],
  },
}])('keeps the hybrid page if the comparison is unsafe (%#)', async candidate => {
  ipc.mockResolvedValueOnce(candidate)
  expect(await engine.recognize(page, 0, undefined, native, 'visible')).toBe(hybrid)
  expect(ipc).toHaveBeenCalledTimes(2)
})

it('keeps the first result if the optional pass fails', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  ipc.mockRejectedValueOnce(new Error('comparison failed'))
  expect(await engine.recognize(page, 0, undefined, native, 'visible')).toBe(hybrid)
})

it.each([1, 2])('honours cancellation during pass %i', async pass => {
  const controller = new AbortController()
  if (pass === 1) {
    ipc.mockReset()
  }
  ipc.mockImplementationOnce(async () => {
    controller.abort()
    return hybrid
  })
  await expect(engine.recognize(page, 0, controller.signal, native, 'visible')).rejects.toMatchObject({ name: 'AbortError' })
  expect(ipc).toHaveBeenCalledTimes(pass)
})

it.each(['\0', '\u0001', '\uE000'])('compares Arabic font mapping failures (%#) with the same raster', async glyph => {
  const broken = layer(text + ' تقرير' + glyph)
  ipc.mockReset().mockResolvedValueOnce(broken).mockResolvedValueOnce(null)
  expect(await engine.recognize(page, 0, undefined, native, 'visible')).toBe(broken)
  expect(ipc).toHaveBeenCalledTimes(2)
  expect(render).toHaveBeenCalledOnce()
})

it('renders the native mask and raster with the same explicit zero rotation', async () => {
  const getViewport = vi.spyOn(page, 'getViewport')
  ipc.mockReset().mockResolvedValue(corrected)
  await engine.recognize(page, 0, undefined, native, 'visible', false, [], 0)
  expect(getViewport).toHaveBeenCalledTimes(2)
  for (const [params] of getViewport.mock.calls) {
    expect(params?.rotation).toBe(0)
  }
})

it('masks surrounding prose without shifting the rotated viewport', async () => {
  const scale = vi.fn()
  const fillRect = vi.fn()
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    scale,
    fillRect,
  } as unknown as CanvasRenderingContext2D)
  ipc.mockReset().mockResolvedValue(corrected)
  await engine.recognize(page, 0, undefined, native, 'visible', false, [], 270, [30, 40, 250, 400])
  expect(scale).toHaveBeenCalledWith(200 / 72, 200 / 72)
  expect(fillRect.mock.calls).toEqual([[0,0,400,31],[0,409,400,600],[0,0,21,600],[259,0,400,600]])
})
