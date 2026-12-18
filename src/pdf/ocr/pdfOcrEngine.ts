import type { PDFPageProxy } from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { PdfPageTextLayer } from '../../uploads/DocumentUploads'

export interface PdfOcrEngine {
  readonly id: 'tesseract' | 'myna'
  start?: () => Promise<void>
  recognize(
    page: PDFPageProxy,
    pageIndex: number,
    signal?: AbortSignal,
    native?: PdfPageTextLayer,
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
