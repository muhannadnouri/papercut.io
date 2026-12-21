import type { PDFDocumentProxy } from 'pdfjs-dist'
import type { TextContent } from 'pdfjs-dist/types/src/display/api'
import {
  loadPdfJs,
  pdfJsAssetRoot,
} from '../pdf/pdfJs'
import { getUploadedPdfAssetUrl } from '../uploads/DocumentUploads'
import { withPdfOcrCanvas } from '../pdf/ocr/pdfOcrEngine'

interface OutlineEntry {
  title: string
  page: number
  depth: number
}

interface NativeNote {
  page: number
  number: number
  targetPage: number
}

export interface PdfNavigation {
  labels: string[]
  outline: OutlineEntry[]
  notes: NativeNote[]
}

async function destination(pdf: PDFDocumentProxy, value: unknown) {
  const dest = typeof value === 'string' ? await pdf.getDestination(value) : value
  if (!Array.isArray(dest)) {
    return
  }
  const ref = dest[0]
  const index = typeof ref === 'number' ? ref : await pdf.getPageIndex(ref)
  if (!Number.isInteger(index) || index < 0 || index >= pdf.numPages) {
    return
  }
  return {
    page: index + 1,
    dest,
  }
}

type Outline = Awaited<ReturnType<PDFDocumentProxy['getOutline']>>
async function readOutline(pdf: PDFDocumentProxy) {
  const outline: PdfNavigation['outline'] = []
  async function visit(items: Outline, depth: number) {
    if (!items || depth > 12) {
      return
    }
    for (const item of items) {
      if (outline.length >= 2000) {
        return
      }
      const target = await destination(pdf, item.dest).catch(() => undefined)
      if (target && item.title.trim()) {
        outline.push({
          title: item.title.trim().slice(0, 500),
          page: target.page,
          depth,
        })
      }
      await visit(item.items, depth + 1)
    }
  }
  await visit(await pdf.getOutline(), 0)
  // Flat automatic per-page bookmarks add no chapter navigation.
  const flatOutline = outline.length === pdf.numPages && outline.every(item => item.depth === 0)
  if (flatOutline && new Set(outline.map(item => item.page)).size === pdf.numPages) {
    return []
  }
  return outline
}

interface Link {
  page: number
  targetPage: number
  rect: number[]
  x: number
  y: number
}

function distance(link: Link, target: Link) {
  if (link.targetPage !== target.page) {
    return Infinity
  }
  const [x0, y0, x1, y1] = target.rect
  return Math.hypot(Math.max(x0 - link.x, 0, link.x - x1), Math.max(y0 - link.y, 0, link.y - y1))
}

async function readNotes(pdf: PDFDocumentProxy, linkType: number, selected?: number[]) {
  const included = selected && new Set(selected)
  const annotations = await pdf.getAnnotationsByType(new Set([linkType]), new Set()) ?? []
  if (annotations.length > 4000) {
    return []
  }
  const links: Link[] = []
  for (const raw of annotations) {
    const item = raw as { pageIndex: number,
      rect: number[],
      dest: unknown }
    if (included && !included.has(item.pageIndex + 1)) {
      continue
    }
    if (!Array.isArray(item.rect) || item.rect.length !== 4 || !item.rect.every(Number.isFinite)) {
      continue
    }
    const target = await destination(pdf, item.dest).catch(() => undefined)
    if (target?.dest[1]?.name !== 'XYZ' || (included && !included.has(target.page))) {
      continue
    }
    const [, , x, y] = target.dest
    if (typeof x !== 'number' || typeof y !== 'number' || !Number.isFinite(x) || !Number.isFinite(y)) {
      continue
    }
    links.push({
      page: item.pageIndex + 1,
      targetPage: target.page,
      rect: item.rect,
      x,
      y,
    })
  }
  const byPage = new Map<number, Link[]>()
  for (const link of links) {
    const pageLinks = byPage.get(link.page) ?? []
    pageLinks.push(link)
    byPage.set(link.page, pageLinks)
  }
  const markers = new Map<Link, Set<number>>()
  function marker(link: Link, content: TextContent) {
    const [x0, y0, x1, y1] = link.rect
    const numbers = new Set<number>()
    for (const item of content.items) {
      if (!('str' in item)) {
        continue
      }
      const match = item.str.trim().match(/^\[?([0-9٠-٩۰-۹]{1,3})\]?[.)]?(?:\s|$)/)
      if (!match) {
        continue
      }
      const [, , , , x, y] = item.transform
      // Only use text whose leading marker intersects the annotation.
      if (x <= x1 + 3 && x + Math.min(item.width, item.height * 2) >= x0 - 3 &&
          y <= y1 + 3 && y + item.height >= y0 - 3) {
        const number = match[1].replace(/[٠-٩۰-۹]/g, digit => String(digit.charCodeAt(0) - (digit <= '٩' ? 0x660 : 0x6f0)))
        numbers.add(Number(number))
      }
    }
    return numbers
  }
  for (const [pageNumber, pageLinks] of byPage) {
    const page = await pdf.getPage(pageNumber)
    const content = await page.getTextContent()
    for (const link of pageLinks) {
      markers.set(link, marker(link, content))
    }
    page.cleanup()
  }
  const sharedNumber = (link: Link, other: Link) => {
    const shared = [...(markers.get(link) ?? [])].filter(number => number > 0 && markers.get(other)?.has(number))
    return shared.length === 1 ? shared[0] : undefined
  }
  const nearest = (link: Link) => {
    const candidates = (byPage.get(link.targetPage) ?? [])
      .filter(other => other !== link && sharedNumber(link, other) !== undefined)
      .map(other => ({
        other,
        distance: distance(link, other),
      }))
      .filter(candidate => candidate.distance <= 50)
      .sort((a, b) => a.distance - b.distance)
    const [closest, runnerUp] = candidates
    const ambiguous = runnerUp && closest.distance + 2 >= runnerUp.distance
    return ambiguous ? undefined : closest?.other
  }
  const pairs = links.flatMap(link => {
    const target = nearest(link)
    if (!target || nearest(target) !== link) {
      return []
    }
    // PDF coordinates increase upward. Take only the forward half of each pair.
    const belowMarker = link.page === target.page && link.rect[1] > target.rect[1]
    return link.page < target.page || belowMarker ? [[link, target]] : []
  })
  const notes: PdfNavigation['notes'] = []
  for (const [link, target] of pairs) {
    const number = sharedNumber(link, target)
    if (number) {
      notes.push({
        page: link.page,
        number,
        targetPage: target.page,
      })
    }
  }
  return notes
}

export async function openSourcePdf(documentUrl: string) {
  const sourceUrl = await getUploadedPdfAssetUrl(documentUrl)
  const pdfjs = await loadPdfJs()
  const assetRoot = pdfJsAssetRoot()
  const task = pdfjs.getDocument({
    url: sourceUrl,
    disableStream: true,
    rangeChunkSize: 1_048_576,
    standardFontDataUrl: `${assetRoot}standard_fonts/`,
    wasmUrl: `${assetRoot}wasm/`,
  })
  return {
    task,
    linkType: pdfjs.AnnotationType.LINK,
  }
}

async function withSourcePdf<T>(documentUrl: string, consume: (pdf: PDFDocumentProxy, linkType: number) => Promise<T>, signal?: AbortSignal): Promise<T> {
  const { task, linkType } = await openSourcePdf(documentUrl)
  const cancel = () => {
    void task.destroy().catch(() => undefined)
  }
  signal?.addEventListener('abort', cancel, { once: true })
  try {
    signal?.throwIfAborted()
    return await consume(await task.promise, linkType)
  } finally {
    signal?.removeEventListener('abort', cancel)
    await task.destroy()
  }
}

/** Read optional navigation from the actual PDF at export time. */
export async function readPdfNavigation(documentUrl: string, selected?: number[], signal?: AbortSignal): Promise<PdfNavigation | undefined> {
  try {
    return await withSourcePdf(documentUrl, async (pdf, linkType) => {
      const [labels, outline, notes] = await Promise.all([
        pdf.getPageLabels().catch(() => null),
        readOutline(pdf).catch(() => []),
        readNotes(pdf, linkType, selected).catch(() => []),
      ])
      if (!labels?.length && !outline.length && !notes.length) {
        return
      }
      return {
        labels: (labels ?? []).map(label => Array.from(label).slice(0, 100).join('')),
        outline,
        notes,
      }
    }, signal)
  } catch {
    return undefined
  }
}

export async function renderPage(pdf: PDFDocumentProxy, number: number, signal?: AbortSignal) {
  const page = await pdf.getPage(number)
  try {
    const { width, height } = page.getViewport({ scale: 1 })
    const scale = Math.min(200 / 72, Math.sqrt(8_990_000 / (width * height)), 4096 / Math.max(width, height))
    const image = await withPdfOcrCanvas(page, scale, signal, canvas => canvas.toDataURL('image/jpeg', 0.9))
    if (!image.startsWith('data:image/jpeg;base64,')) {
      throw new Error('Could not render PDF page')
    }
    return image.slice('data:image/jpeg;base64,'.length)
  } finally {
    page.cleanup()
  }
}

/** Preserve unselected pages using the same bounded PDF rendering path as OCR. */
export async function readPdfPageImages(documentUrl: string, pageCount: number, selected: number[], signal?: AbortSignal, onProgress?: (count: number) => void): Promise<Record<number, string>> {
  return withSourcePdf(documentUrl, async pdf => {
    if (pdf.numPages !== pageCount) {
      throw new Error('PDF page count changed')
    }
    const included = new Set(selected)
    const images: Record<number, string> = {}
    let completed = 0
    let bytes = 0
    for (let number = 1; number <= pageCount; number++) {
      if (included.has(number)) {
        continue
      }
      signal?.throwIfAborted()
      const jpeg = await renderPage(pdf, number, signal)
      bytes += jpeg.length
      if (bytes > 64 * 1024 * 1024) {
        throw new RangeError('PDF page images exceed the export limit')
      }
      images[number] = jpeg
      onProgress?.(++completed)
    }
    return images
  }, signal)
}
