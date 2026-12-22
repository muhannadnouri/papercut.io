import {
  hasBrokenArabicMapping,
  restoreNativeArabic,
} from './nativeArabic'
import type {
  PDFPageProxy,
  TextContent,
  TextItem,
} from 'pdfjs-dist/types/src/display/api'
import {
  deleteUploadedDocument,
  finalizeUploadedPdf,
  getUploadedPdfSource,
  storeUploadedPdfPageText,
  type PdfPageTextLayer,
  type UploadedDocument,
  type UploadedDocumentBatchProgress,
  type UploadedDocumentBatchResult,
} from '../uploads/DocumentUploads'
import {
  loadPdfJs,
  pdfJsAssetRoot,
  pdfLoadErrorMessage,
} from './pdfJs'
import {
  finalizedPdfTextStatus,
  hasPdfPageImages,
  hasUsableNativePdfText,
} from './ocr/pdfOcrReadiness'

import {
  pdfTextVisibility,
  visiblePdfTextContent,
} from './ocr/pdfTextVisibility'

const MAX_PDF_PAGES = 2_000
const THUMBNAIL_MAX_WIDTH = 480
const THUMBNAIL_MAX_HEIGHT = 720

interface PdfImportOptions {
  signal?: AbortSignal
  onProgress?: (progress: UploadedDocumentBatchProgress) => void
  titleOverride?: string
}

/**
 * Complete native-staged PDFs sequentially so PDF.js work remains bounded and
 * one bad PDF becomes a normal batch failure without discarding other imports.
 */
export async function indexImportedPdfs(
  result: UploadedDocumentBatchResult,
  options: PdfImportOptions = {},
): Promise<UploadedDocumentBatchResult> {
  const completed = result.imported.filter((document) => document.sourceKind !== 'pdf' || document.sections > 0)
  const pending = result.imported.filter((document) => document.sourceKind === 'pdf' && document.sections === 0)
  const failures = [...result.failures]

  for (let index = 0; index < pending.length; index += 1) {
    const document = pending[index]
    if (options.signal?.aborted) {
      await removePendingPdfs(pending.slice(index))
      return {
        ...result,
        imported: completed,
        failures,
        cancelled: true,
      }
    }
    const report = (page?: number, pages?: number) => options.onProgress?.({
      phase: 'importing',
      stage: 'extractingPdfText',
      pdf: {
        current: index + 1,
        total: pending.length,
        page,
        pages,
      },
      processed: result.processed,
      total: result.selected,
      imported: Math.max(0, completed.length - result.alreadyInLibrary.length),
      alreadyInLibrary: result.alreadyInLibrary.length,
      failed: failures.length,
      fileName: options.titleOverride ?? document.title,
    })
    report()

    try {
      completed.push(await extractAndIndexPdf(document, report, options.signal, options.titleOverride))
    } catch (error) {
      await deleteUploadedDocument(document.url).catch(() => undefined)
      if (options.signal?.aborted) {
        await removePendingPdfs(pending.slice(index + 1))
        return {
          ...result,
          imported: completed,
          failures,
          cancelled: true,
        }
      }
      failures.push({
        fileName: document.title,
        error: pdfLoadErrorMessage(error),
      })
    }
  }

  return {
    ...result,
    imported: completed,
    failures,
  }
}

async function extractAndIndexPdf(
  document: UploadedDocument,
  report: (page: number, pages: number) => void,
  signal?: AbortSignal,
  titleOverride?: string,
): Promise<UploadedDocument> {
  throwIfAborted(signal)
  const pdfjs = await loadPdfJs()
  const assetRoot = pdfJsAssetRoot()
  const loadingTask = pdfjs.getDocument({
    data: await getUploadedPdfSource(document.url),
    standardFontDataUrl: `${assetRoot}standard_fonts/`,
    wasmUrl: `${assetRoot}wasm/`,
  })

  try {
    const pdf = await loadingTask.promise
    assertPdfPageCount(pdf.numPages)
    const metadata = await pdf.getMetadata().catch(() => null)
    const title = titleOverride ?? metadataTitle(metadata?.info)
    let thumbnail: number[] | undefined
    let hasUsableText = false
    let hasRecognitionCandidate = false

    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      throwIfAborted(signal)
      report(pageNumber, pdf.numPages)
      let page
      let layer: PdfPageTextLayer
      try {
        page = await pdf.getPage(pageNumber)
        const viewport = page.getViewport({ scale: 1 })
        if (pageNumber === 1) {
          thumbnail = await renderFirstPageThumbnail(page).catch((error) => {
            console.warn('Skipping PDF library thumbnail:', error)
            return undefined
          })
        }
        const { content, visibility, hasImages, mixed } = await inspectPdfPage(page, pdfjs.OPS)
        const usableText = content && (mixed || hasUsableNativePdfText(content))
        hasRecognitionCandidate ||= !content || visibility === 'hidden' || (!usableText && hasImages)
        layer = pageTextLayer(
          pdfjs.Util.transform,
          content ?? {
            items: [],
            styles: {},
            lang: null,
          },
          pageNumber - 1,
          viewport.width,
          viewport.height,
          viewport.transform,
          page,
          mixed,
        )
        hasRecognitionCandidate ||= hasBrokenArabicMapping(layer.blocks.map(block => block.text).join(''))
        hasUsableText ||= Boolean(usableText)
      } catch (error) {
        throwIfAborted(signal)
        console.warn('Could not inspect PDF page', pageNumber, error)
        hasRecognitionCandidate = true
        layer = {
          schemaVersion: 1,
          pageIndex: pageNumber - 1,
          width: 1,
          height: 1,
          blocks: [],
        }
      } finally {
        page?.cleanup()
      }
      throwIfAborted(signal)
      await storeUploadedPdfPageText(document.url, layer)
    }

    return finalizeUploadedPdf(
      document.url,
      title,
      pdf.numPages,
      thumbnail,
      finalizedPdfTextStatus(hasUsableText, hasRecognitionCandidate),
    )
  } finally {
    await loadingTask.destroy()
  }
}

/** Keep scan-only OCR searchable, but never merge suppressed runs into painted text. */
export async function inspectPdfPage(page: PDFPageProxy, ops: Awaited<ReturnType<typeof loadPdfJs>>['OPS']) {
  const raw = await page.getTextContent({ disableNormalization: true })
  const operatorList = await page.getOperatorList()
  const paint = pdfTextVisibility(operatorList, ops)
  const mixed = paint === 'mixed'
  return {
    content: mixed ? visiblePdfTextContent(operatorList, ops, raw) : raw,
    visibility: mixed ? 'visible' as const : paint,
    mixed,
    operatorList,
    hasImages: hasPdfPageImages(operatorList.fnArray, ops),
  }
}

export function assertPdfPageCount(pageCount: number): void {
  if (pageCount > MAX_PDF_PAGES) {
    throw new Error(`PDF exceeds the ${MAX_PDF_PAGES}-page import limit`)
  }
}

type Transform = (m1: number[], m2: number[]) => number[]

/** Convert PDF.js items into the versioned page-coordinate contract shared by
 * search now and viewer/TTS highlighting later. */
export function pageTextLayer(
  transform: Transform,
  content: TextContent,
  pageIndex: number,
  width: number,
  height: number,
  viewportTransform: number[],
  page?: Pick<PDFPageProxy, 'commonObjs'>,
  filtered = false,
): PdfPageTextLayer {
  const items = content.items.filter((item): item is TextItem => 'str' in item)
  const blocks: PdfPageTextLayer['blocks'] = items.map((item, order) => {
    const matrix = transform(viewportTransform, item.transform)
    const blockHeight = Math.hypot(matrix[2], matrix[3])
    // A standalone zero-width NUL paints nothing. Keep its EOL and index
    // without inventing a row. Other control glyphs must survive as visible
    // damage markers because NUL can truncate text in downstream consumers.
    const text = item.width === 0 && item.hasEOL && item.str === '\0'
      ? ''
      : item.str.replace(/[^\P{Cc}\t\r\n]/gu, '\uFFFD')
    return {
      text: text + (item.hasEOL ? '\n' : ''),
      bounds: [matrix[4], matrix[5] - blockHeight, Math.abs(item.width), blockHeight] as [number, number, number, number],
      order,
      confidence: null,
    }
  })

  const encoder = new TextEncoder()
  for (const [index, item] of items.entries()) {
    const block = blocks[index]
    if (!block.text.trim()) {
      continue
    }
    const font = page?.commonObjs?.has(item.fontName) ? page.commonObjs.get(item.fontName) : undefined
    const name = typeof font?.name === 'string' ? font.name : ''
    const bold = font?.bold === true || /bold|semibold|demibold/i.test(name)
    const italic = font?.italic === true || /italic|oblique/i.test(name)
    // A raised, smaller number beside normal-sized text is a superscript.
    const [x, y, w, h] = block.bounds
    const superscript = /^\d{1,3}$/.test(item.str.trim()) && [index - 2, index - 1, index + 1, index + 2].some(neighbor => {
      const other = blocks[neighbor]
      if (!other?.text.trim()) {
        return false
      }
      const onPreviousLine = neighbor < index && items.slice(neighbor, index).some(item => item.hasEOL)
      if (onPreviousLine) {
        return false
      }
      const [ox, oy, ow, oh] = other.bounds
      const distance = Math.min(Math.abs(x + w - ox), Math.abs(ox + ow - x))
      const rise = oy + oh - y - h
      const smaller = h <= oh * 0.8
      const raised = rise >= oh * 0.15 && rise <= oh * 0.8
      const adjacent = distance <= oh * 0.6
      return smaller && raised && adjacent
    })
    const flags = (bold ? 1 : 0) | (italic ? 2 : 0) | (superscript ? 4 : 0)
    if (flags) {
      block.styles = [{
        start: 0,
        end: encoder.encode(item.hasEOL ? block.text.slice(0, -1) : block.text).length,
        flags,
      }]
    }
  }

  separatePositionedRuns(blocks)
  const reordered = restoreNativeArabic(blocks, encoder)
  return {
    schemaVersion: filtered || reordered ? 2 : 1,
    pageIndex,
    width,
    height,
    blocks,
  }
}

/** PDF.js can omit both whitespace and EOL between separately drawn cells.
 * Use the same 1.5-height gap as Myna's wide-space rule in either direction.
 * Append outside the styled bytes so search and OCR see the same boundary. */
function separatePositionedRuns(blocks: PdfPageTextLayer['blocks']) {
  for (let i = 1; i < blocks.length; i++) {
    const previous = blocks[i - 1]
    const current = blocks[i]
    if (previous.text.endsWith('\n') || !current.text.trim()) {
      continue
    }
    const [x, y, w, h] = previous.bounds
    const [left, top, width, height] = current.bounds
    const sameRow = top < y + h && y < top + height
    const gap = Math.max(left - x - w, x - left - width)
    if (sameRow && gap > 1.5 * Math.max(h, height)) {
      previous.text += '\n'
    }
  }
}

/** Fit one PDF page into the gallery's retained-cover bounds without upscaling. */
export function pdfThumbnailSize(width: number, height: number): {
  width: number
  height: number
  scale: number
} {
  if (!(width > 0) || !(height > 0)) {
    throw new Error('PDF first page has invalid dimensions')
  }
  const scale = Math.min(1, THUMBNAIL_MAX_WIDTH / width, THUMBNAIL_MAX_HEIGHT / height)
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
    scale,
  }
}

/** Render only page one and immediately release its canvas; cover creation is
 * best-effort so a WebView image-encoding limitation cannot reject an import. */
async function renderFirstPageThumbnail(page: PDFPageProxy): Promise<number[]> {
  const sourceViewport = page.getViewport({ scale: 1 })
  const size = pdfThumbnailSize(sourceViewport.width, sourceViewport.height)
  const viewport = page.getViewport({ scale: size.scale })
  const canvas = document.createElement('canvas')
  canvas.width = size.width
  canvas.height = size.height

  try {
    await page.render({
      canvas,
      viewport,
      background: '#ffffff',
    }).promise
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
    if (!blob) {
      throw new Error('WebView could not encode the PDF thumbnail')
    }
    return Array.from(new Uint8Array(await blob.arrayBuffer()))
  } finally {
    canvas.width = 0
    canvas.height = 0
  }
}

function metadataTitle(info: unknown): string | undefined {
  if (!info || typeof info !== 'object' || !('Title' in info)) {
    return undefined
  }
  const title = (info as { Title?: unknown }).Title
  return typeof title === 'string' && title.trim() ? title.trim() : undefined
}

function throwIfAborted(signal?: AbortSignal): void {
  if (signal?.aborted) {
    throw new DOMException('PDF import cancelled', 'AbortError')
  }
}

async function removePendingPdfs(documents: UploadedDocument[]): Promise<void> {
  await Promise.all(documents.map((document) =>
    deleteUploadedDocument(document.url).catch(() => undefined)))
}
