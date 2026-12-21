import { invoke } from '@tauri-apps/api/core'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import { throwIfPdfAborted } from '../pdfAbort'
import {
  withPdfOcrCanvas,
  type PdfOcrEngine,
} from './pdfOcrEngine'

/** Run the app's optional Myna model through the shared OCR job. */
export function createNativeMynaPdfOcrEngine(): PdfOcrEngine {
  const job = globalThis.crypto?.randomUUID?.() ?? String(Date.now())
  let version: {
    modelRevision: string
    layoutVersion: number
  } | undefined
  let opening: Promise<void> | undefined
  let closing: Promise<void> | undefined
  const start = () => opening ??= invoke<NonNullable<typeof version>>('myna_ocr_start', { job }).then(info => {
    version = info
  })
  return {
    id: 'myna',
    get modelRevision() {
      return version?.modelRevision
    },
    get layoutVersion() {
      return version?.layoutVersion
    },
    start,
    async recognize(page, pageIndex, signal, native, visibility = 'none', hasImages = false, imageRegions = []) {
      const { width, height } = page.getViewport({ scale: 1 })
      // Match the 200 DPI corpus capture, and stay below decoder canvas limits.
      const scale = Math.min(200 / 72, Math.sqrt(8_990_000 / (width * height)), 4096 / Math.max(width, height))
      const png = await withPdfOcrCanvas(page, scale, signal, (canvas) =>
        canvas.toDataURL('image/png').slice('data:image/png;base64,'.length))
      throwIfPdfAborted(signal)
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
          ...(hasImages && native && visibility === 'visible' ? { hasNativeImages: true, imageRegions } : {}),
        },
      })
    },
    async close() {
      if (opening) {
        if (!closing) {
          closing = invoke('myna_ocr_close', { job })
          // If IPC dispatched close before start registered its lease, release
          // the late lease without delaying cancellation on model startup.
          void opening.then(() => invoke('myna_ocr_close', { job })).catch(() => undefined)
        }
        await closing
      }
    },
  }
}
