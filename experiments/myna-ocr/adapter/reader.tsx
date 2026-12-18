import React from 'react'
import {createRoot} from 'react-dom/client'
import i18n from '../../../src/i18n'
import '../../../src/index.css'
import '../../../src/App.css'
import {PdfViewer} from '../../../src/viewers/PdfViewer'
import type {ViewerFindApi, ViewerFindResult, ViewerTextTargetApi} from '../../../src/viewers/types'
import {indexImportedPdfs} from '../../../src/pdf/pdfImport'
import {createMynaPdfOcrEngine} from '../../../src/pdf/ocr/mynaOcr'
import {PDF_OCR_NO_TEXT, recognizePdfDocument} from '../../../src/pdf/ocr/recognizePdf'
import {PdfRecognitionPrompt} from '../../../src/pdf/ocr/PdfRecognitionPrompt'
import {pdfNarrationToReadableSegments, pdfSourceSpansForChunk} from '../../../src/pdf/pdfTts'
import {chunkAudiobookSaveSegmentsWithSpans} from '../../../src/tts/utils/text'
import {createTextTargetPreparation} from '../../../src/tts/playAnywhere/prepareTextTarget'
import type {PdfTtsSourceSpan} from '../../../src/tts/types'
import type {SearchOpenTarget} from '../../../src/types/search'
import {indexedSearchOpenTarget} from '../../../src/utils/searchOpenTarget'
import {
  finalizeUploadedPdf, findUploadedPdfText, getUploadedPdfNarrationSegments, getUploadedPdfPageText,
  getUploadedPdfSource, searchUploadedDocuments, storeUploadedPdfPageText, uploadedPdfHasOcrText,
  type PdfPageTextLayer, type UploadedDocument, type UploadedDocumentBatchResult,
} from '../../../src/uploads/DocumentUploads'

const root = createRoot(document.getElementById('root')!)
const assetUrls = new Map<string, string>()
let afterStore: ((layer: PdfPageTextLayer) => void) | undefined

async function native<T>(command: string, request: Record<string, unknown>): Promise<T> {
  const reply = await fetch('/library', {method: 'POST', body: JSON.stringify({command, request})})
  const result = await reply.json()
  if ('Err' in result) throw new Error(result.Err)
  return result.Ok
}

Object.defineProperty(window, '__TAURI_INTERNALS__', {value: {
  transformCallback: () => 0,
  unregisterCallback() {},
  convertFileSrc: (path: string) => path,
  async invoke(command: string, {request}: {request: Record<string, unknown>}) {
    if (command === 'document_uploads_get_pdf_asset_path') return assetUrls.get(String(request.documentUrl))
    const result = await native(command, request)
    if (command === 'document_uploads_store_pdf_page_text') afterStore?.(request.layer as PdfPageTextLayer)
    return result
  },
}})

function check(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message)
}

async function eventually<T>(check: () => T | undefined, name: string): Promise<T> {
  const end = performance.now() + 10_000
  while (performance.now() < end) {
    const result = check()
    if (result) return result
    await new Promise(resolve => setTimeout(resolve, 30))
  }
  throw new Error('Timed out waiting for ' + name)
}

async function rejects(operation: Promise<unknown>, match: RegExp) {
  try {
    await operation
  } catch (error) {
    check(match.test(String(error)), String(error))
    return
  }
  throw new Error('Expected rejection ' + match)
}

const digest = async (bytes: Uint8Array<ArrayBuffer>) =>
  Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
    byte => byte.toString(16).padStart(2, '0')).join('')

async function run({id, pdfHash, phrase, pageIndex, tesseract}: {
  id: string; pdfHash: string; phrase: string; pageIndex: number; tesseract?: boolean
}) {
  root.render(null)
  const initial = await native<UploadedDocumentBatchResult>('import', {id})
  check(initial.imported.length === 1 && !initial.failures.length, 'Native import failed')
  const url = initial.imported[0].url
  assetUrls.set(url, '/fixtures/' + id + '.pdf')
  check(await digest(new Uint8Array(await getUploadedPdfSource(url))) === pdfHash, 'Imported PDF digest mismatch')
  const indexed = await indexImportedPdfs(initial)
  check(indexed.imported.length === 1 && !indexed.failures.length, 'PDF.js preparation failed')
  const original = indexed.imported[0]
  const before = await findUploadedPdfText(url, phrase)
  const nativeBefore = id === 'hybrid-cargo' ? await findUploadedPdfText(url, 'Nora Vale') : null
  let requests: number[] = []
  const engine = createMynaPdfOcrEngine(async (index, signal) => {
    requests.push(index)
    const response = await fetch('/myna/' + id + '/' + index, {signal})
    check(response.ok, 'No verified Myna result for page ' + index)
    return response.json()
  })
  let cancelled: unknown
  if (id === 'english-operations-scan') {
    const controller = new AbortController()
    afterStore = layer => {
      if (layer.ocr?.engine === 'myna' && layer.pageIndex === 0) controller.abort()
    }
    try {
      await rejects(recognizePdfDocument(original, 'eng', {engine, signal: controller.signal}), /cancelled|abort/i)
    } finally {
      afterStore = undefined
    }
    check(requests.join() === '0', 'Cancellation ran beyond the first checkpoint')
    const staged = await getUploadedPdfPageText(url, 0)
    check(staged.ocr?.engine === 'myna', 'First page did not survive cancellation')
    const stagedPhrase = 'North Pier Operations'
    check((await findUploadedPdfText(url, stagedPhrase)).matchCount === 0, 'Find exposed unfinalized OCR')
    check((await searchUploadedDocuments(stagedPhrase, 20, [url])).results.length === 0, 'FTS exposed unfinalized OCR')
    await rejects(getUploadedPdfNarrationSegments(url), /has not been indexed/)
    await rejects(finalizeUploadedPdf(url, original.title, original.sections + 1), /open PDF page text/)
    check(!await uploadedPdfHasOcrText(url), 'Failed finalization published the OCR marker')
    check((await findUploadedPdfText(url, stagedPhrase)).matchCount === 0, 'Failed finalization replaced the index')
    cancelled = {checkpoint: staged.pageIndex, indexUnchanged: true, markerUnchanged: true}
    requests = []
  }
  const recognition = await recognizePdfDocument(original, id === 'arabic-mixed' ? 'ara' : 'eng',
    tesseract ? {} : {engine})
  check(!recognition.issues.failedPages.length && !recognition.issues.unrecognizedPages.length,
    JSON.stringify(recognition.issues))
  check(await uploadedPdfHasOcrText(url), 'Native OCR marker is missing')
  if (cancelled) check(requests.join() === '1', 'Resume reran a staged Myna page')
  const layer = await getUploadedPdfPageText(url, pageIndex)
  check(tesseract ? !layer.ocr && layer.blocks.some(block => block.confidence !== null)
    : layer.ocr?.engine === 'myna' && layer.blocks.every(block => block.confidence === null), 'Wrong engine provenance')
  if (id === 'rotated-scan') check(layer.width > layer.height && layer.ocr?.textRotation === 90, 'Wrong rotated geometry')
  const find = await findUploadedPdfText(url, phrase)
  check(find.matchCount === 1 && find.pages[0].pageIndex === pageIndex, 'Native Find missed the phrase: ' + phrase)
  const search = await searchUploadedDocuments(phrase, 20, [url], [phrase])
  check(search.results[0]?.url === url && search.results[0].pageIndex === pageIndex, 'Library search missed the page: ' + phrase)
  if (nativeBefore) {
    check(nativeBefore.matchCount === 1 && (await findUploadedPdfText(url, 'Nora Vale')).matchCount === 1,
      'Hybrid reconciling changed native text matches')
    check(before.matchCount === 0 && find.matchCount === 1, 'Hybrid OCR did not add the image-only phrase')
  }
  if (tesseract) {
    const retained = JSON.stringify(layer)
    await recognizePdfDocument(recognition.document, 'eng', {engine, improveIssues: {
      failedPages: [], lowConfidencePages: [pageIndex + 1], unrecognizedPages: [],
    }})
    check(requests.length === 0 && JSON.stringify(await getUploadedPdfPageText(url, pageIndex)) === retained,
      'Myna overwrote accepted Tesseract text')
  }
  if (id === 'english-operations-scan') {
    await rejects(storeUploadedPdfPageText(url, {...layer, blocks: [{...layer.blocks[0], bounds: [-1, 0, 1, 1]}]}), /coordinates/)
    await rejects(storeUploadedPdfPageText(url, {...layer, blocks: [{...layer.blocks[0], text: 'x'.repeat(2 * 1024 ** 2 + 1)}]}), /too much text/)
    await rejects(storeUploadedPdfPageText(url, {...layer, blocks: [{...layer.blocks[0], text: '\0'.repeat(700_000)}]}), /4 MB/)
    await rejects(storeUploadedPdfPageText(url, {...layer, blocks: Array(50_001).fill(layer.blocks[0])}), /too many blocks/)
    check(JSON.stringify(await getUploadedPdfPageText(url, pageIndex)) === JSON.stringify(layer), 'Invalid write changed the sidecar')
    await recognizePdfDocument({...recognition.document, textStatus: 'recognition-available'}, 'eng', {improveIssues: {
      failedPages: [], lowConfidencePages: [pageIndex + 1], unrecognizedPages: [],
    }})
    check(JSON.stringify(await getUploadedPdfPageText(url, pageIndex)) === JSON.stringify(layer),
      'Default retry overwrote accepted Myna text')
  }
  check(await digest(new Uint8Array(await getUploadedPdfSource(url))) === pdfHash, 'Canonical PDF changed')

  let findApi: ViewerFindApi | null = null
  let findResult: ViewerFindResult | undefined
  let textTarget: ViewerTextTargetApi | null = null
  const onFindApiChange = (api: ViewerFindApi | null) => { findApi = api }
  const onFindResult = (result: ViewerFindResult) => { findResult = result }
  const onTextTargetApiChange = (api: ViewerTextTargetApi | null) => { textTarget = api }
  const render = (spans?: PdfTtsSourceSpan[], searchTarget?: SearchOpenTarget) => root.render(
    <div className="app app-reader app-reader-pdf"><PdfViewer key={url} url={url} searchTarget={searchTarget}
      onFindApiChange={onFindApiChange} onFindResult={onFindResult}
      onTextTargetApiChange={onTextTargetApiChange} pdfTtsHighlightSpans={spans} /></div>,
  )
  const selector = `.page[data-page-number="${pageIndex + 1}"]`
  const matchingRange = () => {
    const ranges = CSS.highlights.get('search-target')
    const match = ranges && [...ranges][0]
    return match && (match as Range).startContainer.parentElement?.closest(selector) && match as Range
  }
  render(undefined, indexedSearchOpenTarget(search.results[0], phrase))
  const libraryRange = await eventually(matchingRange, 'Library result highlight')
  check(libraryRange.toString().replace(/\s+/g, ' ').toLowerCase() === phrase.toLowerCase(), 'Library navigation selected different text')
  const readerFind = await eventually(() => findApi || undefined, 'Find API')
  readerFind.clear()
  readerFind.search(phrase)
  const range = await eventually(matchingRange, 'Find highlight')
  check(findResult?.matchCount === 1, 'Reader Find count changed')
  check(range.toString().replace(/\s+/g, ' ').toLowerCase() === phrase.toLowerCase(), 'Find selected different text')
  const rect = range.getBoundingClientRect()
  if (id === 'rotated-scan') check(rect.height > rect.width * 3, 'Rotated Find range is horizontal')
  if (id === 'hybrid-cargo') {
    const native = document.querySelector(selector + ' .textLayer')!
    check(getComputedStyle(native).visibility === 'hidden', 'Both native and merged OCR text layers are selectable')
  }
  const selection = window.getSelection()!
  selection.removeAllRanges()
  selection.addRange(range)
  const selectionApi = await eventually(() => textTarget || undefined, 'TTS text target')
  const captured = selectionApi.captureSelection?.()
  check(captured?.status === 'captured' && captured.point.format === 'pdf', 'TTS capture missed the OCR range')
  const segments = pdfNarrationToReadableSegments(await getUploadedPdfNarrationSegments(url))
  const chunks = chunkAudiobookSaveSegmentsWithSpans(segments).map((chunk, index) => ({
    ...chunk, id: 'stage6-' + index, pdfSourceSpans: pdfSourceSpansForChunk(segments, chunk.sourceSpan),
  }))
  const preparation = createTextTargetPreparation({
    documentUrl: url, docContent: '', chunks, getChunks: async () => chunks,
    getPdfSegments: async () => segments, getPdfPageText: getUploadedPdfPageText,
  })
  const target = await preparation.resolve(url, captured)
  check(target.status === 'resolved', 'TTS could not resolve the OCR selection: ' + JSON.stringify(target))
  const {blockOrder, offset} = captured.point
  selection.removeAllRanges()
  const firstWord = phrase.split(' ')[0]
  render([{pageIndex, blockOrder, startOffset: offset, endOffset: offset + firstWord.length}])
  const band = await eventually(() => document.querySelector(selector + ' .pdf-tts-highlight-band') || undefined, 'TTS highlight')
  const played = band.getBoundingClientRect()
  const match = range.getBoundingClientRect()
  check(played.left >= match.left - 2 && played.top >= match.top - 2 &&
    played.right <= match.right + 2 && played.bottom <= match.bottom + 2,
  'TTS highlight leaves the matched range: ' + JSON.stringify({played, match}))

  return {
    id, before, find, searchPage: search.results[0].pageIndex, nativeBefore, cancelled, requests,
    layer, status: (recognition.document as UploadedDocument).textStatus, issues: recognition.issues,
    narrationSegments: segments.map(segment => segment.text), selection: captured.point, chunkIndex: target.chunkIndex,
    highlight: {width: played.width, height: played.height}, libraryJump: true,
  }
}

async function auditPrompt(language: string, theme: string, size: number, searchable: boolean, review?: 'failed' | 'uncertain' | 'no-text') {
  await i18n.changeLanguage(language)
  document.documentElement.dir = i18n.dir(language)
  document.documentElement.dataset.theme = theme
  document.documentElement.style.fontSize = size + 'px'
  const host = document.getElementById('root')!
  host.removeAttribute('data-submitted-language')
  host.removeAttribute('data-submitted-action')
  const status = review ? {
    status: review === 'no-text' ? 'error' as const : 'recognized' as const,
    format: 'pdf-ocr' as const,
    title: 'Fixture',
    documentUrl: 'fixture.pdf',
    recognitionLanguage: 'eng' as const,
    message: review === 'no-text' ? PDF_OCR_NO_TEXT : undefined,
    recognitionIssues: {
      failedPages: review === 'failed' ? [1] : [], unrecognizedPages: [],
      lowConfidencePages: review === 'uncertain' ? [1] : [],
    },
  } : {status: 'idle' as const}
  root.render(<header className="header doc-header" style={{justifyContent: 'end', display: 'flex'}}>
    <PdfRecognitionPrompt key={language + (review ?? '')} documentUrl="fixture.pdf"
      textStatus={searchable ? 'recognition-available' : 'recognition-required'}
      status={status} onCancel={() => {}} onAccept={() => {host.dataset.submittedAction = 'accept'}}
      onRecognize={(_url, selected, issues) => {
        host.dataset.submittedLanguage = selected
        host.dataset.submittedAction = issues ? 'try-layout' : 'recognize'
      }} />
  </header>)
}

Object.assign(window, {stage6: run, auditPrompt})
