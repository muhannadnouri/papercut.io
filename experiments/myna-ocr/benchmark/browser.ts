import {indexImportedPdfs} from '../../../src/pdf/pdfImport'
import {loadPdfJs, pdfJsAssetRoot} from '../../../src/pdf/pdfJs'
import {pdfOcrRenderScale, recognizePdfDocument, PdfRecognitionNoTextError} from '../../../src/pdf/ocr/recognizePdf'
import {createPdfOcrWorker, recognizePdfPage} from '../../../src/pdf/ocr/tesseractOcr'
import type {PdfOcrLanguage} from '../../../src/pdf/ocr/tesseractOcr'
import type {PdfPageTextLayer, UploadedDocument} from '../../../src/uploads/DocumentUploads'

interface Fixture {
  id: string
  language: string
  expected: string
}

const fixtureUrl = (id: string) => new URL('/corpus/' + id + '.pdf', location.href).href
const languageFor = (fixture: Fixture): PdfOcrLanguage => fixture.language.startsWith('ar') ? 'ara' : 'eng'
const time = () => performance.now() / 1000

function describe(error: unknown) {
  return error instanceof Error ? {type: error.name, message: error.message} : {message: String(error)}
}

async function papercutPdf(fixture: Fixture) {
  const url = fixtureUrl(fixture.id)
  const staged: UploadedDocument = {
    id: fixture.id, url, title: fixture.id, format: 'pdf', sourceKind: 'pdf',
    importedAtMs: 0, bytes: 0, sections: 0, textStatus: 'processing',
  }
  const pages: PdfPageTextLayer[] = []
  const pending = new Map<number, PdfPageTextLayer>()
  Object.defineProperty(window, '__TAURI_INTERNALS__', {
    configurable: true,
    value: {
      convertFileSrc: (path: string) => path,
      async invoke(command: string, {request}: {request: Record<string, unknown>}) {
        if (request.documentUrl !== url) throw new Error('Unexpected document URL')
        switch (command) {
          case 'document_uploads_get_pdf_source': {
            const response = await fetch(url)
            if (!response.ok) throw new Error('PDF source unavailable')
            return response.arrayBuffer()
          }
          case 'document_uploads_get_pdf_asset_path': return url
          case 'document_uploads_begin_pdf_recognition':
          case 'document_uploads_discard_pdf_recognition':
            pending.clear()
            return
          case 'document_uploads_store_pdf_page_text': {
            const layer = request.layer as PdfPageTextLayer
            if (request.attempt) pending.set(layer.pageIndex, layer)
            else pages[layer.pageIndex] = layer
            return
          }
          case 'document_uploads_get_pdf_page_text': {
            const pageIndex = Number(request.pageIndex)
            return request.attempt ? pending.get(pageIndex) : pages[pageIndex]
          }
          case 'document_uploads_finalize_pdf':
            for (const [index, layer] of pending) pages[index] = layer
            pending.clear()
            return {...staged, title: request.title || staged.title, sections: request.pageCount, textStatus: request.textStatus}
          case 'document_uploads_delete': return {id: staged.id, url, bytesFreed: 0}
          default: throw new Error('Unhandled benchmark IPC: ' + command)
        }
      },
    },
  })

  const importStarted = time()
  const result = await indexImportedPdfs({
    selected: 1, processed: 1, imported: [staged], failures: [], alreadyInLibrary: [], cancelled: false,
  })
  const importSeconds = time() - importStarted
  const current = result.imported[0]
  const nativePages = pages.slice()
  let issues, error, recognitionSeconds
  let finalStatus = current?.textStatus
  if (current && current.textStatus !== 'ready') {
    const recognizeStarted = time()
    try {
      const recognized = await recognizePdfDocument(current, languageFor(fixture))
      issues = recognized.issues
      finalStatus = recognized.document.textStatus
    } catch (failure) {
      error = describe(failure)
      if (failure instanceof PdfRecognitionNoTextError) issues = failure.issues
    }
    recognitionSeconds = time() - recognizeStarted
  }
  return {
    id: fixture.id, importSeconds, recognitionSeconds, language: languageFor(fixture),
    importStatus: current?.textStatus, finalStatus, importFailures: result.failures, issues,
    recognitionError: error, nativePages, pages,
  }
}

async function sharedRasters(fixtures: Fixture[]) {
  const pdfjs = await loadPdfJs()
  const assets = pdfJsAssetRoot()
  const workers = new Map<PdfOcrLanguage, Awaited<ReturnType<typeof createPdfOcrWorker>>>()
  const workerStartup: Partial<Record<PdfOcrLanguage, number>> = {}
  const firstPageSeconds: Partial<Record<PdfOcrLanguage, number>> = {}
  const rows = []

  try {
    for (const fixture of fixtures) {
      const loading = pdfjs.getDocument({
        url: fixtureUrl(fixture.id), standardFontDataUrl: assets + 'standard_fonts/', wasmUrl: assets + 'wasm/',
      })
      try {
        const pdf = await loading.promise
        for (let index = 0; index < pdf.numPages; index++) {
          const page = await pdf.getPage(index + 1)
          const original = page.getViewport({scale: 1})
          const viewport = page.getViewport({scale: pdfOcrRenderScale(original.width, original.height)})
          const canvas = document.createElement('canvas')
          canvas.width = Math.max(1, Math.round(viewport.width))
          canvas.height = Math.max(1, Math.round(viewport.height))
          try {
            await page.render({canvas, viewport, background: '#ffffff'}).promise
            const png = await new Promise<Blob>((resolve, reject) =>
              canvas.toBlob((blob) => blob ? resolve(blob) : reject(new Error('PNG encoding failed')), 'image/png'),
            )
            const raster = 'rasters/' + fixture.id + '-' + index + '.png'
            const digest = await crypto.subtle.digest('SHA-256', await png.arrayBuffer())
            const raster_sha256 = Array.from(new Uint8Array(digest), (value) => value.toString(16).padStart(2, '0')).join('')
            const saved = await fetch('/' + raster, {method: 'POST', body: png})
            if (!saved.ok) throw new Error('Shared raster could not be saved')
            const language = languageFor(fixture)
            const workerStarted = time()
            let worker = workers.get(language)
            const cold = !worker
            if (!worker) {
              worker = await createPdfOcrWorker(language)
              workers.set(language, worker)
              workerStartup[language] = time() - workerStarted
            }
            const started = time()
            let layer, error
            try {
              layer = await recognizePdfPage(worker, canvas, index, original.width, original.height)
            } catch (failure) {
              error = describe(failure)
            }
            const seconds = time() - started
            if (cold) firstPageSeconds[language] = time() - workerStarted
            rows.push({
              id: fixture.id, index, language, cold, raster, raster_sha256,
              pixel_width: canvas.width, pixel_height: canvas.height, layer, error, seconds,
            })
          } finally {
            canvas.width = canvas.height = 0
            page.cleanup()
          }
        }
      } finally {
        await loading.destroy()
      }
    }
  } finally {
    for (const worker of workers.values()) await worker.terminate()
  }
  return {pages: rows, workerStartup, firstPageSeconds, pdfjs: pdfjs.version}
}

interface RasterReceipt {
  id: string
  index: number
  language: PdfOcrLanguage
  raster: string
  layer: PdfPageTextLayer
}

async function retryRasters(receipts: RasterReceipt[]) {
  const workers = new Map<PdfOcrLanguage, Awaited<ReturnType<typeof createPdfOcrWorker>>>()
  const rows = []
  try {
    for (const receipt of receipts) {
      const {id, index, language, raster} = receipt
      let worker = workers.get(language)
      if (!worker) {
        worker = await createPdfOcrWorker(language, true)
        workers.set(language, worker)
      }
      const response = await fetch('/' + raster)
      if (!response.ok) throw new Error('Shared raster unavailable for retry')
      const image = await createImageBitmap(await response.blob())
      const canvas = document.createElement('canvas')
      canvas.width = image.width
      canvas.height = image.height
      try {
        canvas.getContext('2d')!.drawImage(image, 0, 0)
        const layer = await recognizePdfPage(worker, canvas, index, receipt.layer.width, receipt.layer.height)
        rows.push({id, index, layer})
      } finally {
        canvas.width = canvas.height = 0
        image.close()
      }
    }
  } finally {
    for (const worker of workers.values()) await worker.terminate()
  }
  return {pages: rows}
}

Object.assign(window, {benchmark: {papercutPdf, sharedRasters, retryRasters}})
