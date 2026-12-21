import type { PDFPageProxy } from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

import type { PdfTextVisibility } from './pdfTextVisibility'

export type PdfOcrEngineId = 'tesseract' | 'myna'

export interface PdfOcrEngine {
  readonly id: PdfOcrEngineId
  readonly modelRevision?: string
  readonly layoutVersion?: number
  start?: () => Promise<void>
  recognize(
    page: PDFPageProxy,
    pageIndex: number,
    signal?: AbortSignal,
    native?: PdfPageTextLayer,
    visibility?: PdfTextVisibility,
    hasImages?: boolean,
    imageRegions?: Array<[number, number, number, number]>,
  ): Promise<PdfPageTextLayer | null>
  close(): Promise<void>
}

export function pdfOcrEngineOf(layer: PdfPageTextLayer): PdfOcrEngine['id'] | undefined {
  if (layer.blocks.length === 0) {
    return
  }
  return layer.ocr?.engine ?? (layer.blocks.some(block => block.confidence !== null) ? 'tesseract' : undefined)
}

export function throwIfPdfOcrAborted(signal?: AbortSignal): void {
  if (signal?.aborted) {
    throw new DOMException('PDF text recognition cancelled', 'AbortError')
  }
}

/** Render only one bounded page at a time, and release its canvas on every exit. */
export async function withPdfOcrCanvas<T>(
  page: PDFPageProxy,
  scale: number,
  signal: AbortSignal | undefined,
  consume: (canvas: HTMLCanvasElement) => T | Promise<T>,
): Promise<T> {
  throwIfPdfOcrAborted(signal)
  const viewport = page.getViewport({ scale })
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(viewport.width))
  canvas.height = Math.max(1, Math.round(viewport.height))
  const render = page.render({
    canvas,
    viewport,
    background: '#ffffff',
  })
  let onAbort: (() => void) | undefined
  const cancel = () => render.cancel()
  signal?.addEventListener('abort', cancel, { once: true })
  try {
    await render.promise
    throwIfPdfOcrAborted(signal)
    // Terminating a Tesseract worker does not settle an in-flight recognize().
    if (!signal) {
      return await consume(canvas)
    }
    const aborted = new Promise<never>((_, reject) => {
      onAbort = () => reject(signal.reason)
      signal.addEventListener('abort', onAbort, { once: true })
    })
    return await Promise.race([consume(canvas), aborted])
  } finally {
    if (onAbort) {
      signal?.removeEventListener('abort', onAbort)
    }
    signal?.removeEventListener('abort', cancel)
    canvas.width = 0
    canvas.height = 0
  }
}
