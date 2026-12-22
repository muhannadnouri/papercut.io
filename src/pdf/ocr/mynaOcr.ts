import { invoke } from '@tauri-apps/api/core'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'
import {
  isMynaCorrection,
  pageText,
  retainsStructure,
  textDamage,
} from './mynaTextQuality'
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
    async recognize(page, pageIndex, signal, native, visibility = 'none', hasImages = false, imageRegions = [], rotation, region) {
      const { width, height } = page.getViewport({
        scale: 1,
        rotation,
      })
      // Match the 200 DPI corpus capture, and stay below decoder canvas limits.
      const scale = Math.min(200 / 72, Math.sqrt(8_990_000 / (width * height)), 4096 / Math.max(width, height))
      const png = await withPdfOcrCanvas(page, scale, signal, (canvas) => {
        // Keep the viewport origin so all native masks and returned boxes
        // still agree. Leave room for ascenders outside PDF font bounds.
        if (region) {
          const ctx = canvas.getContext('2d')
          if (!ctx) {
            throw new Error('Cannot mask PDF region')
          }
          const [left, top, right, bottom] = region
          ctx.scale(scale, scale)
          ctx.fillStyle = 'white'
          ctx.fillRect(0, 0, width, Math.max(0, top - 9))
          ctx.fillRect(0, bottom + 9, width, height)
          ctx.fillRect(0, 0, Math.max(0, left - 9), height)
          ctx.fillRect(right + 9, 0, width, height)
        }
        return canvas.toDataURL('image/png').slice('data:image/png;base64,'.length)
      }, rotation)
      throwIfPdfAborted(signal)
      // Reuse the bounded raster and image coordinates. Only the text mask changes.
      const empty: PdfPageTextLayer = {
        schemaVersion: 1,
        pageIndex,
        width,
        height,
        blocks: [],
      }
      const read = (source: PdfPageTextLayer, paint: typeof visibility) =>
        invoke<PdfPageTextLayer | null>('myna_ocr_recognize', {
          job,
          page: {
            native: source,
            png,
            visibility: paint,
            ...(hasImages && native && visibility === 'visible' ? {
              hasNativeImages: true,
              imageRegions,
            } : {}),
          },
        })
      const hybrid = await read(native ?? empty, visibility)
      throwIfPdfAborted(signal)
      if (!hybrid?.ocr || !native?.blocks.length || visibility === 'hidden') {
        return hybrid
      }
      const before = pageText(hybrid)
      if (textDamage(before) < 2) {
        return hybrid
      }
      let raster
      try {
        raster = await read(empty, 'none')
      } catch (error) {
        throwIfPdfAborted(signal)
        console.warn('Myna could not compare the page image', error)
        return hybrid
      }
      throwIfPdfAborted(signal)
      if (!raster?.ocr || (raster.ocr.needsReview && !hybrid.ocr.needsReview)) {
        return hybrid
      }
      return retainsStructure(hybrid, raster) && isMynaCorrection(before, pageText(raster)) ? raster : hybrid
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
