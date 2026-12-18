import { invoke } from '@tauri-apps/api/core'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  throwIfPdfOcrAborted,
  withPdfOcrCanvas,
  type PdfOcrEngine,
} from './pdfOcrEngine'

export const MYNA_OCR_MODEL_REVISION = 'cb972d4a26b23913321752586b580e673c678feb'

interface MynaLine {
  id: number
  source: 'ocr' | 'text'
  direction: number
  text: string
  box: { px: number[] }
}

interface MynaPage {
  index: number
  width: number
  height: number
  rotation: number
  lines: MynaLine[]
  blocks: Array<{ order: number;
    lines: number[] }>
}

type Geometry = Pick<PdfPageTextLayer, 'pageIndex' | 'width' | 'height'> & { rotation: number }
type Bounds = PdfPageTextLayer['blocks'][number]['bounds']
type TextRotation = NonNullable<PdfPageTextLayer['ocr']>['textRotation']

/** Run the app's optional Myna model through the shared OCR job. */
export function createNativeMynaPdfOcrEngine(): PdfOcrEngine {
  const job = globalThis.crypto?.randomUUID?.() ?? String(Date.now())
  let opening: Promise<void> | undefined
  let closing: Promise<void> | undefined
  const start = () => opening ??= invoke('myna_ocr_start', { job })
  return {
    id: 'myna',
    start,
    async recognize(page, pageIndex, signal, native, visibility = 'none') {
      const { width, height } = page.getViewport({ scale: 1 })
      // Match the 200 DPI corpus capture, and stay below decoder canvas limits.
      const scale = Math.min(200 / 72, Math.sqrt(8_990_000 / (width * height)), 4096 / Math.max(width, height))
      const png = await withPdfOcrCanvas(page, scale, signal, (canvas) =>
        canvas.toDataURL('image/png').slice('data:image/png;base64,'.length))
      throwIfPdfOcrAborted(signal)
      return invoke<PdfPageTextLayer | null>('myna_ocr_recognize', {
        job,
        page: {
          native: native ?? {
            schemaVersion: 1,
            pageIndex,
            width,
            height,
            blocks: [],
          },
          png,
          visibility,
        },
      })
    },
    async close() {
      if (opening) {
        await (closing ??= opening.then(() => invoke('myna_ocr_close', { job })))
      }
    },
  }
}

/** The caller supplies page results from a verified conversion of this exact PDF. */
export function createMynaPdfOcrEngine(
  readPage: (index: number, signal?: AbortSignal) => Promise<unknown>,
): PdfOcrEngine {
  return {
    id: 'myna',
    async recognize(page, pageIndex, signal, native) {
      const raw = await readPage(pageIndex, signal)
      throwIfPdfOcrAborted(signal)
      const { width, height } = page.getViewport({ scale: 1 })
      return mynaPdfPageTextLayer(raw, {
        pageIndex,
        width,
        height,
        rotation: page.rotate,
      }, native)
    },
    async close() {},
  }
}

/** Map Myna's ordered lines in rendered pixels to PDF.js points, top-left first. */
export function mynaPdfPageTextLayer(raw: unknown, geometry: Geometry, native?: PdfPageTextLayer): PdfPageTextLayer | null {
  if (!raw || typeof raw !== 'object') {
    throw new Error('Myna OCR page is missing')
  }
  const page = raw as MynaPage
  const { pageIndex, width, height, rotation } = geometry
  if (!Number.isSafeInteger(pageIndex) || pageIndex < 0 || page.index !== pageIndex || page.rotation !== rotation ||
      ![width, height, page.width, page.height].every(value => Number.isFinite(value) && value > 0) ||
      Math.abs((page.width / page.height) / (width / height) - 1) > 0.005 ||
      !Array.isArray(page.lines) || page.lines.length > 50_000 ||
      !Array.isArray(page.blocks) || page.blocks.length > 50_000) {
    throw new Error('Myna OCR page geometry or inventory is invalid')
  }
  const byId = new Map<number, MynaLine>()
  for (const line of page.lines) {
    if (!line || !Number.isSafeInteger(line.id) || line.id < 0 || byId.has(line.id)) {
      throw new Error('Myna OCR line ID is invalid')
    }
    byId.set(line.id, line)
  }
  const orders = new Set<number>()
  for (const block of page.blocks) {
    if (!block || !Number.isSafeInteger(block.order) || block.order < 0 || orders.has(block.order) ||
        !Array.isArray(block.lines) || block.lines.length > byId.size) {
      throw new Error('Myna OCR reading order is invalid')
    }
    orders.add(block.order)
  }

  const recognized: Bounds[] = []
  const textRegions: Bounds[] = []
  const nativeText: string[] = []
  const blocks: PdfPageTextLayer['blocks'] = []
  let textRotation: TextRotation | undefined
  for (const block of [...page.blocks].sort((left, right) => left.order - right.order)) {
    // shortcut: use Myna's assigned line order, revisit unassigned detections
    // only when their position and coverage can be verified.
    for (const id of block.lines) {
      const line = byId.get(id)
      if (!line || typeof line.text !== 'string' || !['ocr', 'text'].includes(line.source)) {
        throw new Error('Myna OCR line reference is invalid')
      }
      byId.delete(id)
      const text = line.text.trim()
      if (!text) {
        continue
      }
      if (line.direction !== 0 && line.direction !== 90 && line.direction !== 180 && line.direction !== 270) {
        throw new Error('Myna OCR line rotation is invalid')
      }
      if (textRotation !== undefined && line.direction !== textRotation) {
        throw new Error('Myna OCR page has mixed text rotations')
      }
      textRotation = line.direction
      const box = line.box?.px
      if (!Array.isArray(box) || box.length !== 4 || !box.every(Number.isFinite)) {
        throw new Error('Myna OCR line bounds are invalid')
      }
      const [x0, y0, x1, y1] = box
      if (!(x0 >= 0 && y0 >= 0 && x0 < x1 && y0 < y1 && x1 <= page.width && y1 <= page.height)) {
        throw new Error('Myna OCR line lies outside the source page')
      }
      const bounds: Bounds = [x0 / page.width * width, y0 / page.height * height,
        (x1 - x0) / page.width * width, (y1 - y0) / page.height * height]
      if (line.source === 'text') {
        nativeText.push(text)
        textRegions.push(bounds)
      } else {
        recognized.push(bounds)
      }
      blocks.push({
        text: text + '\n',
        bounds,
        order: blocks.length,
        confidence: null,
      })
    }
  }
  if (recognized.length === 0) {
    return null
  }
  if (native) {
    const normalized = (text: string) => text.normalize('NFC').replace(/\s+/gu, ' ').trim()
    if (normalized(native.blocks.map(block => block.text).join('')) !== normalized(nativeText.join(' ')) ||
        recognized.length * textRegions.length > 100_000 ||
        recognized.some(ocr => textRegions.some(text => overlaps(ocr, text)))) {
      throw new Error('Myna OCR could not reconcile the page’s native text and image regions')
    }
  }
  return {
    schemaVersion: 1,
    pageIndex,
    width,
    height,
    blocks,
    ocr: {
      engine: 'myna',
      modelRevision: MYNA_OCR_MODEL_REVISION,
      textRotation: textRotation ?? 0,
    },
  }
}

function overlaps(a: Bounds, b: Bounds): boolean {
  return Math.min(a[0] + a[2], b[0] + b[2]) > Math.max(a[0], b[0]) &&
    Math.min(a[1] + a[3], b[1] + b[3]) > Math.max(a[1], b[1])
}
