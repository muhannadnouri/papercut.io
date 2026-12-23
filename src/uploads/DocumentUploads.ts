import type {
  OutlineEntry,
  ReaderDocument,
} from '../viewers/types'
import type { SearchMode } from '../types/search'

export type UploadedDocumentTextStatus =
  | 'processing'
  | 'ready'
  | 'recognition-available'
  | 'recognition-required'

export interface PdfReview {
  imageOnly?: boolean
  failedPages: number[]
  unrecognizedPages: number[]
  lowConfidencePages: number[]
  engine: 'myna' | 'tesseract'
  language: 'eng' | 'ara'
}

export interface UploadedDocument {
  ocrReview?: PdfReview
  importImageWarnings?: Record<string, number>
  sourceFormatting?: { policy: string;
    warnings: string[] }
  id: string
  url: string
  title: string
  originalFileName?: string | null
  format: 'html' | string
  sourceKind: 'html' | 'pdf'
  importedAtMs: number
  bytes: number
  sections: number
  coverMediaType?: string | null
  textStatus: UploadedDocumentTextStatus
  ocrGeneration?: number
}

export interface UploadedDocumentSearchResult {
  id: string
  documentId: string
  url: string
  title: string
  excerpt: string
  sectionTitle?: string | null
  sectionIndex: number
  pageIndex?: number | null
  matchScope?: 'section' | 'document'
  matchingSections: number
  matchCount?: number | null
  passages: UploadedDocumentSearchPassage[]
  matchLocations: UploadedDocumentSearchLocation[]
  termMatches: UploadedDocumentSearchTermMatch[]
}

export interface UploadedDocumentSearchPassage {
  excerpt: string
  sectionTitle?: string | null
  sectionIndex: number
  pageIndex?: number | null
}

export interface UploadedDocumentSearchLocation {
  binIndex: number
  sectionIndex: number
  pageIndex?: number | null
  matchCount: number
  text?: string | null
}

export interface UploadedDocumentSearchTermMatch {
  term: string
  matchingSections: number
  sectionIndex?: number | null
  pageIndex?: number | null
  text?: string | null
  matched?: boolean
}

export interface UploadedDocumentSearchResponse {
  results: UploadedDocumentSearchResult[]
  totalDocuments: number
  totalMatchingSections: number
  suggestedQuery?: string
}

export interface UploadedDocumentConcordanceEntry {
  occurrenceIndex: number
  sectionOccurrenceIndex: number
  excerpt: string
  sectionTitle?: string | null
  sectionIndex: number
  pageIndex?: number | null
}

export interface UploadedDocumentConcordanceResponse {
  totalMatches: number
  entries: UploadedDocumentConcordanceEntry[]
  nextOffset?: number | null
}

export type UploadedDocumentSearchStage =
  | 'findingCandidates'
  | 'verifyingPhrases'
  | 'buildingResults'

interface UploadedDocumentSource {
  outline?: OutlineEntry[]
  html: string
  assetPaths: Record<string, string>
}

export interface UploadedDocumentDeleteResult {
  id: string
  url: string
  bytesFreed: number
}

export interface UploadedDocumentDeleteBatchFailure {
  documentUrl: string
  error: string
}

export interface UploadedDocumentDeleteBatchProgress {
  phase: 'deleting' | 'completed'
  processed: number
  total: number
  deleted: number
  failed: number
  documentUrl?: string | null
}

export interface UploadedDocumentDeleteBatchResult {
  selected: number
  processed: number
  deleted: UploadedDocumentDeleteResult[]
  failures: UploadedDocumentDeleteBatchFailure[]
  bytesFreed: number
}

export interface UploadedDocumentBatchFailure {
  fileName: string
  error: string
}

export type UploadedDocumentImportStage =
  | 'detectingFormat'
  | 'readingFile'
  | 'preparingDocument'
  | 'preparingBook'
  | 'storingDocument'
  | 'extractingPdfText'

export interface UploadedDocumentBatchProgress {
  phase: 'importing' | 'completed' | 'cancelled'
  stage?: UploadedDocumentImportStage | null
  pdf?: { current: number;
    total: number;
    page?: number;
    pages?: number }
  processed: number
  total: number
  imported: number
  alreadyInLibrary: number
  failed: number
  fileName?: string | null
}

export interface UploadedDocumentBatchResult {
  selected: number
  processed: number
  imported: UploadedDocument[]
  alreadyInLibrary: string[]
  failures: UploadedDocumentBatchFailure[]
  cancelled: boolean
}

export interface PdfPageTextLayer {
  structure?: Record<string, number>
  hasPreview?: boolean
  /** Version 2 has filtered or reordered native runs with different indices from PDF.js. */
  schemaVersion: 1 | 2
  pageIndex: number
  width: number
  height: number
  ocr?: {
    engine: 'myna'
    modelRevision: string
    textRotation: 0 | 90 | 180 | 270
    blockRotations?: Array<0 | 90 | 180 | 270>
    layoutVersion?: number
    needsReview?: boolean
    blankPage?: boolean
    readingLayout?: Array<{ kind: string;
      value?: { art?: boolean;
        uncovered?: boolean;
        rows?: Array<Array<string | null>>;
        rtl?: boolean;
        headers?: number } | string[] }>
  }
  blocks: Array<{
    text: string
    bounds: [number, number, number, number]
    order: number
    confidence: number | null
    styles?: Array<{ start: number;
      end: number;
      flags: number }>
  }>
}

export interface PdfNarrationSegment {
  text: string
  sourceRuns: Array<{
    pageIndex: number
    blockOrder: number
    startOffset: number
    endOffset: number
    sourceStartOffset: number
    sourceEndOffset: number
  }>
}

export interface PdfFindResult {
  matchCount: number
  pages: Array<{
    pageIndex: number
    matchCount: number
  }>
}

const DOCUMENT_IMPORT_PROGRESS_EVENT = 'document-uploads-import-progress'
const DOCUMENT_DELETE_PROGRESS_EVENT = 'document-uploads-delete-progress'

export interface UploadedLibraryFolder {
  id: string
  parentId?: string | null
  name: string
  depth: number
  sortOrder: number
  createdAtMs: number
  updatedAtMs: number
}

export interface UploadedDocumentLocation {
  documentId: string
  folderId?: string | null
  sortOrder: number
}

export interface UploadedLibraryOrganization {
  folders: UploadedLibraryFolder[]
  documentLocations: UploadedDocumentLocation[]
}

export interface UploadedLibraryOrderItem {
  itemType: 'folder' | 'document'
  id: string
}

export function isUploadedDocumentUrl(url: string): boolean {
  return /^\/uploads\/[a-fA-F0-9]+\.(?:html|pdf)(?:[#?].*)?$/.test(url)
}

export function isUploadedHtmlDocumentUrl(url: string): boolean {
  return /^\/uploads\/[a-fA-F0-9]+\.html(?:[#?].*)?$/.test(url)
}

export function isUploadedPdfDocumentUrl(url: string): boolean {
  return /^\/uploads\/[a-fA-F0-9]+\.pdf(?:[#?].*)?$/.test(url)
}

export async function importDocumentBatch(): Promise<UploadedDocumentBatchResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentBatchResult>('document_uploads_import_batch')
}

export async function importDocumentFolder(): Promise<UploadedDocumentBatchResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentBatchResult>('document_uploads_import_folder')
}

/** Native drop and platform file-open entry points share Rust's normal format,
 * size, duplicate, and parser validation instead of parallel importers. */
export async function importDocumentPaths(paths: string[]): Promise<UploadedDocumentBatchResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentBatchResult>('document_uploads_import_paths', {
    request: { paths },
  })
}

/** Drain file-association requests queued before React was ready or while a
 * Library operation was active. Values can be paths or mobile provider URLs. */
export async function takeOpenDocumentSources(): Promise<string[]> {
  const invoke = await loadTauriInvoke()
  return invoke<string[]>('open_documents_take_sources')
}

/** The event only wakes the consumer. Native sources wait for a drain;
 * useOpenDocumentRequests retains unfinished sources after that handoff. */
export async function listenOpenDocumentRequests(handler: () => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {}
  }
  const mod = await import('@tauri-apps/api/event')
  return mod.listen('open-documents', handler)
}

/** Create a local plain-text document without reading from the clipboard or
 * staging a temporary file; Rust applies the same TXT validation and parser. */
export async function importPastedText(title: string, text: string): Promise<UploadedDocument> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocument>('document_uploads_import_pasted_text', {
    request: {
      title,
      text,
    },
  })
}

export async function cancelDocumentBatch(): Promise<boolean> {
  const invoke = await loadTauriInvoke()
  return invoke<boolean>('document_uploads_cancel_import_batch')
}

export async function listenDocumentBatchProgress(
  handler: (progress: UploadedDocumentBatchProgress) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {}
  }
  const mod = await import('@tauri-apps/api/event')
  return mod.listen<UploadedDocumentBatchProgress>(DOCUMENT_IMPORT_PROGRESS_EVENT, (event) => {
    handler(event.payload)
  })
}

export async function listUploadedDocuments(): Promise<UploadedDocument[]> {
  if (!isTauriRuntime()) {
    return []
  }
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocument[]>('document_uploads_list')
}

export async function updateUploadedDocumentTitle(
  documentUrl: string,
  title: string,
): Promise<UploadedDocument> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocument>('document_uploads_update_title', {
    request: {
      documentUrl,
      title,
    },
  })
}

export async function searchUploadedDocuments(
  query: string,
  limit = 50,
  documentUrls?: string[],
  exactPhrases?: string[],
  onProgress: (stage: UploadedDocumentSearchStage) => void = () => {},
  mode: SearchMode = 'all',
): Promise<UploadedDocumentSearchResponse> {
  const hasExactPhrases = exactPhrases?.some((phrase) => phrase.trim().length > 0) ?? false
  if (!isTauriRuntime() || (query.trim().length === 0 && !hasExactPhrases)) {
    return {
      results: [],
      totalDocuments: 0,
      totalMatchingSections: 0,
    }
  }
  const mod = await import('@tauri-apps/api/core')
  const progress = new mod.Channel<UploadedDocumentSearchStage>(onProgress)
  return mod.invoke<UploadedDocumentSearchResponse>('document_uploads_search', {
    request: {
      query,
      limit,
      documentUrls,
      exactPhrases,
      mode,
    },
    onProgress: progress,
  })
}

export async function findUploadedDocumentOccurrences(
  documentUrl: string,
  query: string,
  offset = 0,
  limit = 50,
): Promise<UploadedDocumentConcordanceResponse> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentConcordanceResponse>('document_uploads_concordance', {
    request: {
      documentUrl,
      query,
      offset,
      limit,
    },
  })
}

/** Background source reads skip navigation metadata and retain the HTML string contract. */
export async function getUploadedDocumentSource(documentUrl: string): Promise<string> {
  return (await getUploadedReaderDocument(documentUrl, false)).html
}

/** Load HTML and optional navigation in one request scoped to the opened upload. */
export async function getUploadedReaderDocument(documentUrl: string, includeOutline = true): Promise<ReaderDocument> {
  const mod = await import('@tauri-apps/api/core')
  const source = await mod.invoke<UploadedDocumentSource>('document_uploads_get_source', {
    request: { documentUrl },
    includeOutline,
  })
  return {
    html: resolveUploadedDocumentAssets(source, mod.convertFileSrc),
    outline: source.outline ?? [],
  }
}

/**
 * Resolve only generated markers that Rust paired with validated absolute paths.
 * Do not broaden this into generic HTML URL rewriting: that would bypass the
 * sanitizer/storage contract and could expose unrelated local files.
 */
export function resolveUploadedDocumentAssets(
  source: UploadedDocumentSource,
  convertFileSrc: (path: string) => string,
): string {
  return source.html.replace(
    /data-papercut-asset="(image-[a-f0-9]{64}\.(?:png|jpg|gif|webp|svg))"/g,
    (attribute, fileName: string) => {
      const path = source.assetPaths[fileName]
      if (!path) {
        return attribute
      }
      return `src="${escapeHtmlAttribute(convertFileSrc(path))}" ${attribute}`
    },
  )
}

/** Keep converted asset URLs inert when inserted into already-sanitized HTML. */
function escapeHtmlAttribute(value: string): string {
  return value.replaceAll('&', '&amp;').replaceAll('"', '&quot;')
}

export async function getUploadedDocumentCover(documentUrl: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null
  }
  const invoke = await loadTauriInvoke()
  return invoke<string | null>('document_uploads_get_cover', {
    request: { documentUrl },
  })
}

export async function getUploadedPdfSource(documentUrl: string): Promise<Uint8Array> {
  const invoke = await loadTauriInvoke()
  const source = await invoke<ArrayBuffer | Uint8Array | number[]>('document_uploads_get_pdf_source', {
    request: { documentUrl },
  })
  if (source instanceof Uint8Array) {
    return source
  }
  return new Uint8Array(source)
}

export async function getUploadedPdfAssetUrl(documentUrl: string): Promise<string> {
  const mod = await import('@tauri-apps/api/core')
  const path = await mod.invoke<string>('document_uploads_get_pdf_asset_path', {
    request: { documentUrl },
  })
  return mod.convertFileSrc(path)
}

export async function getUploadedPdfNarrationSegments(
  documentUrl: string,
): Promise<PdfNarrationSegment[]> {
  const invoke = await loadTauriInvoke()
  return invoke<PdfNarrationSegment[]>('document_uploads_get_pdf_narration_segments', {
    request: { documentUrl },
  })
}

export async function beginUploadedPdfRecognition(documentUrl: string, attempt: string): Promise<void> {
  const invoke = await loadTauriInvoke()
  await invoke<void>('document_uploads_begin_pdf_recognition', {
    request: {
      documentUrl,
      attempt,
    },
  })
}

export async function discardUploadedPdfRecognition(documentUrl: string, attempt: string): Promise<void> {
  const invoke = await loadTauriInvoke()
  await invoke<void>('document_uploads_discard_pdf_recognition', {
    request: {
      documentUrl,
      attempt,
    },
  })
}

export async function getUploadedPdfPageText(
  documentUrl: string,
  pageIndex: number,
  attempt?: string,
): Promise<PdfPageTextLayer> {
  const invoke = await loadTauriInvoke()
  return invoke<PdfPageTextLayer>('document_uploads_get_pdf_page_text', {
    request: {
      documentUrl,
      pageIndex,
      attempt,
    },
  })
}

export async function uploadedPdfHasOcrText(documentUrl: string): Promise<boolean> {
  const invoke = await loadTauriInvoke()
  return invoke<boolean>('document_uploads_pdf_has_ocr_text', {
    request: { documentUrl },
  })
}

export async function findUploadedPdfText(
  documentUrl: string,
  query: string,
): Promise<PdfFindResult> {
  const invoke = await loadTauriInvoke()
  return invoke<PdfFindResult>('document_uploads_find_pdf_text', {
    request: {
      documentUrl,
      query,
    },
  })
}

export async function storeUploadedPdfPageText(
  documentUrl: string,
  layer: PdfPageTextLayer,
  attempt?: string,
): Promise<void> {
  const invoke = await loadTauriInvoke()
  await invoke<void>('document_uploads_store_pdf_page_text', {
    request: {
      documentUrl,
      layer,
      attempt,
    },
  })
}

export async function finalizeUploadedPdf(
  documentUrl: string,
  title: string | undefined,
  pageCount: number,
  thumbnail?: number[],
  textStatus: Exclude<UploadedDocumentTextStatus, 'processing'> = 'ready',
  attempt?: string,
  review?: PdfReview,
  acceptedPages?: number[],
): Promise<UploadedDocument> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocument>('document_uploads_finalize_pdf', {
    request: {
      documentUrl,
      title,
      pageCount,
      thumbnail,
      textStatus,
      attempt,
      review,
      acceptedPages,
    },
  })
}

export async function deleteUploadedDocument(documentUrl: string): Promise<UploadedDocumentDeleteResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentDeleteResult>('document_uploads_delete', {
    request: { documentUrl },
  })
}

export async function deleteUploadedDocuments(documentUrls: string[]): Promise<UploadedDocumentDeleteBatchResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentDeleteBatchResult>('document_uploads_delete_batch', {
    request: { documentUrls },
  })
}

export async function listenDocumentDeleteProgress(
  handler: (progress: UploadedDocumentDeleteBatchProgress) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {}
  }
  const mod = await import('@tauri-apps/api/event')
  return mod.listen<UploadedDocumentDeleteBatchProgress>(DOCUMENT_DELETE_PROGRESS_EVENT, (event) => {
    handler(event.payload)
  })
}

export async function getUploadedLibraryOrganization(): Promise<UploadedLibraryOrganization> {
  if (!isTauriRuntime()) {
    return {
      folders: [],
      documentLocations: [],
    }
  }
  const invoke = await loadTauriInvoke()
  return invoke<UploadedLibraryOrganization>('document_uploads_library_organization')
}

export async function createUploadedLibraryFolder(parentId: string | null, name: string): Promise<UploadedLibraryFolder> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedLibraryFolder>('document_uploads_create_folder', {
    request: {
      parentId,
      name,
    },
  })
}

export async function renameUploadedLibraryFolder(folderId: string, name: string): Promise<UploadedLibraryFolder> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedLibraryFolder>('document_uploads_rename_folder', {
    request: {
      folderId,
      name,
    },
  })
}

export async function deleteUploadedLibraryFolder(folderId: string): Promise<UploadedDocumentDeleteBatchResult> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedDocumentDeleteBatchResult>('document_uploads_delete_folder', {
    request: { folderId },
  })
}

export async function moveUploadedLibraryItems(documentIds: string[], folderIds: string[], folderId: string | null): Promise<UploadedLibraryOrganization> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedLibraryOrganization>('document_uploads_move_items', {
    request: {
      folderIds,
      documentIds,
      folderId,
    },
  })
}

export async function reorderUploadedLibrary(parentId: string | null, items: UploadedLibraryOrderItem[]): Promise<UploadedLibraryOrganization> {
  const invoke = await loadTauriInvoke()
  return invoke<UploadedLibraryOrganization>('document_uploads_reorder_library', {
    request: {
      parentId,
      items,
    },
  })
}

function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

async function loadTauriInvoke(): Promise<<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>> {
  const mod = await import('@tauri-apps/api/core')
  return mod.invoke
}
