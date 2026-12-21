import { pdfReviewPageCount } from '../pdf/ocr/pdfRecognitionPromptState'
import { createNativeMynaPdfOcrEngine } from '../pdf/ocr/mynaOcr'
import type { PdfOcrEngineId } from '../pdf/ocr/pdfOcrEngine'
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import type { DocumentInfo } from '../types/search'
import {
  importDocumentPhotos as importDocumentPhotosSource,
  scanDocument as scanDocumentSource,
  type DocumentScanSetup,
} from '../document-scanner/documentScanner'
import { indexImportedPdfs } from '../pdf/pdfImport'
import {
  PDF_OCR_NO_TEXT,
  PdfRecognitionNoTextError,
  recognizePdfDocument,
  type PdfRecognitionResult,
  type PdfRecognitionIssues,
  type PdfRecognitionProgress,
} from '../pdf/ocr/recognizePdf'
import type { PdfOcrLanguage } from '../pdf/ocr/tesseractOcr'
import {
  PDF_OCR_INTERRUPTED,
  clearPdfRecognitionJob,
  getInterruptedPdfRecognitionJob,
  newPdfRecognitionAttempt,
  savePdfRecognitionJob,
} from '../pdf/ocr/pdfRecognitionJob'
import {
  cancelDocumentBatch as cancelDocumentBatchSource,
  discardUploadedPdfRecognition,
  createUploadedLibraryFolder,
  deleteUploadedDocument,
  deleteUploadedDocuments,
  deleteUploadedLibraryFolder,
  getUploadedLibraryOrganization,
  importDocumentBatch as importDocumentBatchSource,
  importDocumentFolder as importDocumentFolderSource,
  importDocumentPaths as importDocumentPathsSource,
  importPastedText as importPastedTextSource,
  listUploadedDocuments,
  listenDocumentBatchProgress,
  listenDocumentDeleteProgress,
  moveUploadedLibraryItems,
  renameUploadedLibraryFolder,
  updateUploadedDocumentTitle,
  type UploadedDocument,
  type UploadedDocumentBatchProgress,
  type UploadedDocumentBatchResult,
  type UploadedDocumentDeleteBatchProgress,
  type UploadedDocumentDeleteBatchResult,
  type UploadedLibraryOrganization,
  type UploadedLibraryFolder,
} from '../uploads/DocumentUploads'

type UploadedLibraryState = {
  documents: UploadedDocument[]
  organization: UploadedLibraryOrganization
}

const IMPORT_NOTICE_MS = 6000
export const LIBRARY_OPERATION_IN_PROGRESS = 'library-operation-in-progress'
const DOCUMENT_BATCH_IMPORT_FORMATS = ['batch', 'drop', 'open', 'folder', 'scan', 'photos'] as const
type DocumentBatchImportFormat = typeof DOCUMENT_BATCH_IMPORT_FORMATS[number]

export function isDocumentBatchImportFormat(format: DocumentImportStatus['format']): format is DocumentBatchImportFormat {
  return DOCUMENT_BATCH_IMPORT_FORMATS.some(candidate => candidate === format)
}

type ImportCancellation = {
  phase: 'preparing' | 'native' | 'frontend'
  abort: AbortController
  nativeCancelPending: boolean
}

// Keep operation state locale-neutral so the owning UI can translate it and
// isolate user titles without parsing preformatted English messages.
export type DocumentImportStatus = {
  status: 'idle' | 'importing' | 'imported' | 'recognizing' | 'recognized' | 'deleting' | 'deleted' | 'cancelled' | 'error'
  format?: DocumentBatchImportFormat | 'paste' | 'pdf-ocr' | 'delete-batch'
  title?: string
  bytesFreed?: number
  message?: string
  batchProgress?: UploadedDocumentBatchProgress
  batchResult?: UploadedDocumentBatchResult
  deleteProgress?: UploadedDocumentDeleteBatchProgress
  deleteResult?: UploadedDocumentDeleteBatchResult
  recognitionProgress?: PdfRecognitionProgress
  retrySummary?: PdfRecognitionResult['retrySummary']
  recognitionIssues?: PdfRecognitionIssues
  recognitionLanguage?: PdfOcrLanguage
  recognitionEngine?: PdfOcrEngineId
  documentUrl?: string
  cancelRequested?: boolean
  cancelError?: string
  libraryRefreshFailed?: boolean
  refreshing?: boolean
  finishingSaved?: boolean
  deletingFolder?: boolean
  discardFailed?: boolean
  resumeFailed?: boolean
  recognitionDeferred?: boolean
}

interface DocumentCollectionImportOptions {
  recognitionLanguage?: DocumentScanSetup['recognitionLanguage']
  titleOverride?: string
  onAdmitted?: () => void
}

export function libraryNoticeTone(status: DocumentImportStatus) {
  const { batchResult: batch, deleteResult: deletion } = status
  if (status.message === PDF_OCR_INTERRUPTED || status.recognitionDeferred ||
    (status.status === 'recognized' && pdfReviewPageCount(status.recognitionIssues) > 0) ||
    batch?.imported.some(doc => doc.sourceFormatting?.warnings.length ||
      Object.values(doc.importImageWarnings ?? {}).some(count => count > 0)) ||
    (batch?.failures.length && batch.imported.length) ||
    (deletion?.failures.length && deletion.deleted.length)) {
    return 'warning'
  }
  if (status.status === 'error' || batch?.failures.length || deletion?.failures.length) {
    return 'error'
  }
  if (status.libraryRefreshFailed) {
    return status.status === 'idle' ? 'error' : 'warning'
  }
  if (status.status === 'cancelled' || batch?.alreadyInLibrary?.length) {
    return 'info'
  }
  return status.status
}

export function shouldAutoDismissDocumentImport(status: DocumentImportStatus): boolean {
  const tone = libraryNoticeTone(status)
  return tone === 'imported' || tone === 'deleted' || tone === 'recognized' || tone === 'info'
}

export function shouldRecognizeImportedScan(
  document: UploadedDocument,
  language?: DocumentScanSetup['recognitionLanguage'],
): boolean {
  return scanOcrLanguage(language) !== null &&
    document.sourceKind === 'pdf' &&
    (document.textStatus === 'recognition-required' ||
      document.textStatus === 'recognition-available')
}

/** Map the capture UI choice to the bundled Tesseract language identifiers. */
function scanOcrLanguage(
  language?: DocumentScanSetup['recognitionLanguage'],
): PdfOcrLanguage | null {
  if (language === 'english') {
    return 'eng'
  }
  if (language === 'arabic') {
    return 'ara'
  }
  return null
}

async function loadUploadedLibrary(): Promise<UploadedLibraryState> {
  const [documents, organization] = await Promise.all([
    listUploadedDocuments(),
    getUploadedLibraryOrganization(),
  ])
  return {
    documents,
    organization,
  }
}

/**
 * Keeps uploaded document data and library organization in sync with the
 * Tauri upload APIs. App-wide follow-up work, like opening imported documents
 * or clearing search results, stays in App where those dependencies live.
 */
export function useUploadedLibrary() {
  const [uploadedDocuments, setUploadedDocuments] = useState<UploadedDocument[]>([])
  const [uploadedLibraryOrganization, setUploadedLibraryOrganization] = useState<UploadedLibraryOrganization>({
    folders: [],
    documentLocations: [],
  })
  const [documentImport, setDocumentImport] = useState<DocumentImportStatus>({ status: 'idle' })
  const [operationInProgress, setOperationInProgress] = useState(false)
  const [inventoryLoaded, setInventoryLoaded] = useState(false)
  const inventoryRead = useRef(0)
  const appliedInventoryRead = useRef(0)
  const [pausedNotice, setPausedNotice] = useState<DocumentImportStatus>()
  const operationInProgressRef = useRef(false)
  const importCancellation = useRef<ImportCancellation | null>(null)

  const isOperationInProgress = useCallback(() => operationInProgressRef.current, [])

  const beginOperation = useCallback(() => {
    if (operationInProgressRef.current) {
      return false
    }
    operationInProgressRef.current = true
    setPausedNotice(undefined)
    setOperationInProgress(true)
    return true
  }, [])

  const endOperation = useCallback(() => {
    operationInProgressRef.current = false
    setOperationInProgress(false)
  }, [])

  /** Mount and explicit refresh share one read order. Apply documents and folders together. */
  const refreshUploadedLibrary = useCallback(async ({ requireReconciled = false }: { requireReconciled?: boolean } = {}) => {
    const request = ++inventoryRead.current
    let library: UploadedLibraryState
    try {
      library = await loadUploadedLibrary()
    } catch (err) {
      if (request === inventoryRead.current || (requireReconciled && appliedInventoryRead.current < request)) {
        throw err
      }
      return
    }
    if (request !== inventoryRead.current) {
      if (requireReconciled && appliedInventoryRead.current < request) {
        throw new Error('Library refresh was superseded before reconciliation')
      }
      return
    }
    setUploadedDocuments(library.documents)
    setUploadedLibraryOrganization(library.organization)
    appliedInventoryRead.current = request
    setDocumentImport(current => current.libraryRefreshFailed ? {
      ...current,
      libraryRefreshFailed: false,
    } : current)

    setInventoryLoaded(true)
  }, [])

  // A read failure after a committed write must not replace the write's outcome.
  const refreshLibraryAfterMutation = useCallback(async () => {
    try {
      await refreshUploadedLibrary({ requireReconciled: true })
      return true
    } catch (err) {
      console.warn('Unable to refresh the Library after a change:', err)
      return false
    }
  }, [refreshUploadedLibrary])

  // A committed write is newer than any inventory read already in flight.
  const applyConfirmedImports = useCallback((imported: UploadedDocument[]) => {
    inventoryRead.current += 1
    const importedIds = new Set(imported.map(document => document.id))
    setUploadedDocuments(current => [
      ...imported,
      ...current.filter(document => !importedIds.has(document.id)),
    ])
  }, [])

  const removeConfirmedDeletes = useCallback((deletedIds: ReadonlySet<string>) => {
    inventoryRead.current += 1
    setUploadedDocuments(current => current.filter(document => !deletedIds.has(document.id)))
    setUploadedLibraryOrganization(current => ({
      ...current,
      documentLocations: current.documentLocations.filter(location => !deletedIds.has(location.documentId)),
    }))
  }, [])

  const replaceUploadedDocument = useCallback((updated: UploadedDocument) => {
    inventoryRead.current += 1
    setUploadedDocuments(documents => documents.map(document => (
      document.id === updated.id ? updated : document
    )))
  }, [])

  const applyConfirmedFolder = useCallback((folder: UploadedLibraryFolder) => {
    inventoryRead.current += 1
    setUploadedLibraryOrganization(current => ({
      ...current,
      folders: [...current.folders.filter(existing => existing.id !== folder.id), folder],
    }))
  }, [])

  const removeConfirmedFolderTree = useCallback((folderId: string) => {
    inventoryRead.current += 1
    setUploadedLibraryOrganization(current => {
      const removed = new Set<string>()
      function collect(id: string) {
        if (removed.has(id)) {
          return
        }
        removed.add(id)
        current.folders.filter(folder => folder.parentId === id).forEach(folder => collect(folder.id))
      }
      collect(folderId)
      return {
        folders: current.folders.filter(folder => !removed.has(folder.id)),
        documentLocations: current.documentLocations.filter(location => !location.folderId || !removed.has(location.folderId)),
      }
    })
  }, [])

  useEffect(() => {
    void refreshUploadedLibrary().catch(err => console.warn('Unable to load uploaded documents:', err))
    return () => {
      inventoryRead.current += 1
    }
  }, [refreshUploadedLibrary])

  // A Library notice can temporarily hide recovery. The viewer must still
  // offer the saved operation instead of letting a new retry replace it.
  const interrupted = useMemo(() => inventoryLoaded && !operationInProgress && documentImport.status !== 'recognizing'
    ? getInterruptedPdfRecognitionJob() : null, [inventoryLoaded, operationInProgress, documentImport.status])
  const recovery = useMemo<DocumentImportStatus | undefined>(() => {
    if (!interrupted) {
      return
    }
    const document = uploadedDocuments.find(candidate => candidate.url === interrupted.documentUrl)
    if (!document || document.sourceKind !== 'pdf' ||
        (interrupted.attempt && interrupted.generation !== document.ocrGeneration)) {
      return
    }
    return {
      status: 'error',
      format: 'pdf-ocr',
      title: document.title,
      documentUrl: document.url,
      message: PDF_OCR_INTERRUPTED,
      recognitionLanguage: interrupted.language,
      recognitionEngine: interrupted.engine,
    }
  }, [interrupted, uploadedDocuments])

  useEffect(() => {
    if (interrupted && !recovery) {
      clearPdfRecognitionJob(interrupted.documentUrl)
    } else if (recovery && documentImport.status === 'idle' && !documentImport.libraryRefreshFailed) {
      setDocumentImport(recovery)
    }
  }, [documentImport, interrupted, recovery])

  useEffect(() => {
    if (operationInProgress || pausedNotice === documentImport || !shouldAutoDismissDocumentImport(documentImport)) {
      return
    }
    const timer = window.setTimeout(() => {
      setDocumentImport((current) => current === documentImport ? { status: 'idle' } : current)
    }, IMPORT_NOTICE_MS)
    return () => window.clearTimeout(timer)
  }, [documentImport, pausedNotice, operationInProgress])

  const dismissDocumentImportStatus = useCallback(() => {
    setPausedNotice(undefined)
    setDocumentImport(current => current.message === PDF_OCR_INTERRUPTED ? current : { status: 'idle' })
  }, [])

  const discardRecognition = useCallback(async () => {
    const job = getInterruptedPdfRecognitionJob()
    if (documentImport.message !== PDF_OCR_INTERRUPTED || !job ||
      job.documentUrl !== documentImport.documentUrl || !beginOperation()) {
      return
    }
    try {
      if (job.attempt) {
        await discardUploadedPdfRecognition(job.documentUrl, job.attempt)
      }
      clearPdfRecognitionJob(job.documentUrl)
      setDocumentImport({ status: 'idle' })
    } catch {
      setDocumentImport(current => ({
        ...current,
        discardFailed: true,
      }))
    } finally {
      endOperation()
    }
  }, [documentImport, beginOperation, endOperation])

  /** Keep automatic scan OCR and manual recognition on the same progress and
   * error lifecycle; callers remain responsible for refreshing their own data. */
  const runPdfRecognition = useCallback(async (
    document: UploadedDocument,
    recognitionLanguage: PdfOcrLanguage,
    signal: AbortSignal,
    improveIssues?: PdfRecognitionIssues,
    recognitionEngine: PdfOcrEngineId = 'tesseract',
    attempt = newPdfRecognitionAttempt(),
  ) => {
    let opened = false
    setDocumentImport({
      status: 'recognizing',
      format: 'pdf-ocr',
      title: document.title,
      documentUrl: document.url,
      recognitionLanguage,
      recognitionEngine,
    })
    try {
      const recognition = await recognizePdfDocument(document, recognitionLanguage, {
        signal,
        attempt,
        onStarted: () => {
          opened = true
          savePdfRecognitionJob(document.url, recognitionLanguage, attempt, improveIssues, recognitionEngine, document.ocrGeneration)
        },
        improveIssues,
        engine: recognitionEngine === 'myna' ? createNativeMynaPdfOcrEngine() : undefined,
        onProgress: (recognitionProgress) => {
          setDocumentImport((current) => current.status === 'recognizing' && current.format === 'pdf-ocr'
            ? {
              ...current,
              recognitionProgress,
            }
            : current)
        },
      })
      clearPdfRecognitionJob(document.url)
      setDocumentImport({
        status: 'recognized',
        format: 'pdf-ocr',
        title: recognition.document.title,
        documentUrl: recognition.document.url,
        recognitionIssues: recognition.issues,
        retrySummary: recognition.retrySummary,
        recognitionLanguage,
        recognitionEngine,
      })
      return recognition
    } catch (err) {
      if (!opened && getInterruptedPdfRecognitionJob()?.documentUrl === document.url) {
        setDocumentImport({
          status: 'error',
          format: 'pdf-ocr',
          title: document.title,
          documentUrl: document.url,
          message: PDF_OCR_INTERRUPTED,
          recognitionLanguage,
          recognitionEngine,
          resumeFailed: !signal.aborted,
        })
        return null
      }
      const cancelled = signal.aborted || (err instanceof DOMException && err.name === 'AbortError')
      const message = err instanceof Error ? err.message : String(err)
      setDocumentImport({
        status: cancelled ? 'cancelled' : 'error',
        format: 'pdf-ocr',
        title: document.title,
        message: message === PDF_OCR_NO_TEXT ? PDF_OCR_NO_TEXT : cancelled ? undefined : message,
        documentUrl: document.url,
        recognitionIssues: err instanceof PdfRecognitionNoTextError ? err.issues : undefined,
        recognitionLanguage,
        recognitionEngine,
      })
      if (opened) {
        clearPdfRecognitionJob(document.url)
      }
      return null
    }
  }, [])

  /** Subscribe before opening native selection UI so the shared import paths
   * retain even their first progress event and use one partial-result flow. */
  const importDocumentCollection = useCallback(async (
    format: DocumentBatchImportFormat,
    importer: () => Promise<UploadedDocumentBatchResult>,
    options: DocumentCollectionImportOptions = {},
  ): Promise<UploadedDocumentBatchResult | null> => {
    if (!beginOperation()) {
      if (format === 'open') {
        throw new Error(LIBRARY_OPERATION_IN_PROGRESS)
      }
      return null
    }
    const cancellation: ImportCancellation = {
      phase: 'preparing',
      abort: new AbortController(),
      nativeCancelPending: false,
    }
    importCancellation.current = cancellation
    setDocumentImport({
      status: 'importing',
      format,
    })
    let unlisten: (() => void) | undefined
    try {
      options.onAdmitted?.()
      unlisten = await listenDocumentBatchProgress((batchProgress) => {
        if (importCancellation.current !== cancellation || cancellation.phase !== 'native') {
          return
        }
        setDocumentImport((current) => current.status === 'importing' && current.format === format
          ? {
            ...current,
            batchProgress,
          }
          : current)
      })
      const { abort } = cancellation
      if (abort.signal.aborted) {
        setDocumentImport({
          status: 'cancelled',
          format,
        })
        return null
      }
      cancellation.phase = 'native'
      const nativeResult = await importer()
      cancellation.phase = 'frontend'
      const finishingSaved = nativeResult.cancelled || cancellation.nativeCancelPending
      cancellation.nativeCancelPending = false
      // A native Cancel can arrive after the last copy. Index what reached disk
      // unless the user cancels the new phase too.
      setDocumentImport(current => ({
        ...current,
        cancelRequested: false,
        cancelError: undefined,
        finishingSaved,
      }))
      let batchResult = await indexImportedPdfs(nativeResult, {
        signal: abort.signal,
        titleOverride: options.titleOverride,
        onProgress: (batchProgress) => {
          setDocumentImport((current) => current.status === 'importing' && current.format === format
            ? {
              ...current,
              batchProgress,
            }
            : current)
        },
      })
      const recognitionLanguage = finishingSaved || batchResult.cancelled || abort.signal.aborted
        ? null : scanOcrLanguage(options.recognitionLanguage)
      const recognitionCandidate = recognitionLanguage
        ? batchResult.imported.find((document) => shouldRecognizeImportedScan(
          document,
          options.recognitionLanguage,
        ))
        : undefined
      const recognitionDeferred = Boolean(recognitionCandidate && getInterruptedPdfRecognitionJob())
      if (recognitionCandidate && recognitionLanguage && !recognitionDeferred) {
        const recognition = await runPdfRecognition(
          recognitionCandidate,
          recognitionLanguage,
          abort.signal,
        )
        if (recognition) {
          const recognized = recognition.document
          batchResult = {
            ...batchResult,
            imported: batchResult.imported.map((document) => (
              document.id === recognized.id ? recognized : document
            )),
          }
        }
        applyConfirmedImports(batchResult.imported)
        const libraryRefreshFailed = !await refreshLibraryAfterMutation()
        if (batchResult.failures.length > 0) {
          setDocumentImport({
            status: 'error',
            format,
            batchResult,
            libraryRefreshFailed,
          })
        } else if (libraryRefreshFailed) {
          setDocumentImport(current => ({
            ...current,
            libraryRefreshFailed,
          }))
        }
        return batchResult
      }
      const importedDocuments = batchResult.imported.length > 0
      if (importedDocuments) {
        applyConfirmedImports(batchResult.imported)
        setDocumentImport(current => ({
          ...current,
          refreshing: true,
        }))
      }
      const libraryRefreshFailed = importedDocuments && !await refreshLibraryAfterMutation()
      setDocumentImport({
        status: batchResult.failures.length > 0
          ? 'error'
          : batchResult.cancelled ? 'cancelled' : 'imported',
        format,
        batchResult,
        recognitionDeferred,
        libraryRefreshFailed,
      })
      return batchResult
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      const cancelled = cancellation.abort.signal.aborted || message.toLowerCase().includes('cancelled') ||
        (err instanceof DOMException && err.name === 'AbortError')
      setDocumentImport({
        status: cancelled ? 'cancelled' : 'error',
        format,
        message: cancelled ? undefined : message,
      })
      return null
    } finally {
      importCancellation.current = null
      endOperation()
      unlisten?.()
    }
  }, [applyConfirmedImports, beginOperation, endOperation, refreshLibraryAfterMutation, runPdfRecognition])

  const importDocumentBatch = useCallback(
    () => importDocumentCollection('batch', importDocumentBatchSource),
    [importDocumentCollection],
  )

  const importDocumentFolder = useCallback(
    () => importDocumentCollection('folder', importDocumentFolderSource),
    [importDocumentCollection],
  )

  const importDocumentPaths = useCallback(
    (paths: string[], format: 'drop' | 'open' = 'drop', onAdmitted?: () => void) => (
      importDocumentCollection(format, () => importDocumentPathsSource(paths), { onAdmitted })
    ),
    [importDocumentCollection],
  )

  /** Keep pasted text in the same exclusive Library-operation lifecycle while
   * allowing the dialog to retain user input when native validation fails. */
  const importPastedText = useCallback(async (title: string, text: string) => {
    if (!beginOperation()) {
      throw new Error(LIBRARY_OPERATION_IN_PROGRESS)
    }
    setDocumentImport({
      status: 'importing',
      format: 'paste',
      title,
    })
    try {
      const document = await importPastedTextSource(title, text)
      applyConfirmedImports([document])
      const libraryRefreshFailed = !await refreshLibraryAfterMutation()
      setDocumentImport({
        status: 'imported',
        format: 'paste',
        title: document.title,
        libraryRefreshFailed,
      })
      return document
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      setDocumentImport({
        status: 'error',
        format: 'paste',
        title,
        message,
      })
      throw err
    } finally {
      endOperation()
    }
  }, [applyConfirmedImports, beginOperation, endOperation, refreshLibraryAfterMutation])

  const scanDocument = useCallback(
    (setup: DocumentScanSetup) => importDocumentCollection(
      'scan',
      () => scanDocumentSource(setup),
      {
        recognitionLanguage: setup.recognitionLanguage,
        titleOverride: setup.title,
      },
    ),
    [importDocumentCollection],
  )

  const importDocumentPhotos = useCallback(
    (setup: DocumentScanSetup) => importDocumentCollection(
      'photos',
      () => importDocumentPhotosSource(setup),
      {
        recognitionLanguage: setup.recognitionLanguage,
        titleOverride: setup.title,
      },
    ),
    [importDocumentCollection],
  )

  /** Run the selected packaged recognizer for one PDF with missing text, then
   * replace its page index through the normal finalizer. */
  const recognizeDocumentText = useCallback(async (
    documentUrl: string,
    recognitionLanguage: PdfOcrLanguage = 'eng',
    improveIssues?: PdfRecognitionIssues,
    recognitionEngine?: PdfOcrEngineId,
    intent?: 'resume',
  ): Promise<boolean> => {
    const document = uploadedDocuments.find((candidate) => candidate.url === documentUrl)
    if (!document || !beginOperation()) {
      return false
    }

    const abort = new AbortController()
    importCancellation.current = {
      phase: 'frontend',
      abort,
      nativeCancelPending: false,
    }
    try {
      // Restoring the idle state reveals the only pending recovery notice.
      const pending = getInterruptedPdfRecognitionJob()
      if (pending ? intent !== 'resume' || pending.documentUrl !== document.url ||
        (pending.attempt && pending.generation !== document.ocrGeneration) : intent === 'resume') {
        setDocumentImport({ status: 'idle' })
        return false
      }
      const recognition = await runPdfRecognition(
        document,
        pending?.language ?? recognitionLanguage,
        abort.signal,
        pending ? pending.improveIssues : improveIssues,
        pending ? pending.engine ?? 'tesseract' : recognitionEngine,
        pending?.attempt,
      )
      if (!recognition) {
        return false
      }
      replaceUploadedDocument(recognition.document)
      return true
    } finally {
      importCancellation.current = null
      endOperation()
    }
  }, [beginOperation, endOperation, replaceUploadedDocument, runPdfRecognition, uploadedDocuments])

  /** Native batches stop between files. PDF extraction and OCR own a separate abort signal. */
  const cancelDocumentBatch = useCallback(async (): Promise<void> => {
    const owner = importCancellation.current
    if (!owner || owner.nativeCancelPending || owner.abort.signal.aborted) {
      return
    }
    const requestNativeCancel = owner.phase === 'native'
    owner.nativeCancelPending = requestNativeCancel
    setDocumentImport(current => ({
      ...current,
      cancelRequested: true,
      cancelError: undefined,
    }))
    if (!requestNativeCancel) {
      owner.abort.abort()
      return
    }
    try {
      const nativeCancelled = await cancelDocumentBatchSource()
      if (importCancellation.current === owner && owner.phase === 'native' && !nativeCancelled) {
        owner.nativeCancelPending = false
        setDocumentImport(current => ({
          ...current,
          cancelRequested: false,
          cancelError: '',
        }))
      }
    } catch (err) {
      if (importCancellation.current === owner && owner.phase === 'native') {
        owner.nativeCancelPending = false
        setDocumentImport(current => ({
          ...current,
          cancelRequested: false,
          cancelError: err instanceof Error ? err.message : String(err),
        }))
      }
    }
  }, [])

  const deleteDocument = useCallback(async (doc: DocumentInfo): Promise<boolean> => {
    if (doc.source !== 'upload' || !beginOperation()) {
      return false
    }

    setDocumentImport({
      status: 'deleting',
      title: doc.title,
    })
    try {
      const result = await deleteUploadedDocument(doc.url)
      removeConfirmedDeletes(new Set([result.id]))
      const libraryRefreshFailed = !await refreshLibraryAfterMutation()
      setDocumentImport({
        status: 'deleted',
        title: doc.title,
        bytesFreed: result.bytesFreed,
        libraryRefreshFailed,
      })
      return true
    } catch (err) {
      setDocumentImport({
        status: 'error',
        message: err instanceof Error ? err.message : String(err),
      })
      return false
    } finally {
      endOperation()
    }
  }, [beginOperation, endOperation, refreshLibraryAfterMutation, removeConfirmedDeletes])

  const updateDocumentTitle = useCallback(async (
    documentUrl: string,
    title: string,
  ): Promise<UploadedDocument> => {
    if (!beginOperation()) {
      throw new Error(LIBRARY_OPERATION_IN_PROGRESS)
    }
    try {
      const updated = await updateUploadedDocumentTitle(documentUrl, title)
      replaceUploadedDocument(updated)
      return updated
    } finally {
      endOperation()
    }
  }, [beginOperation, endOperation, replaceUploadedDocument])

  /** Keep document and recursive-folder deletion on one native progress and
   * refresh lifecycle, including refresh after a command-level partial error. */
  const runDeleteOperation = useCallback(async (
    operation: () => Promise<UploadedDocumentDeleteBatchResult>,
    folderId?: string,
  ): Promise<UploadedDocumentDeleteBatchResult | null> => {
    if (!beginOperation()) {
      return null
    }
    setDocumentImport({
      status: 'deleting',
      format: 'delete-batch',
      deletingFolder: Boolean(folderId),
    })
    let unlisten: (() => void) | undefined
    try {
      unlisten = await listenDocumentDeleteProgress((deleteProgress) => {
        setDocumentImport((current) => current.status === 'deleting' && current.format === 'delete-batch'
          ? {
            ...current,
            deleteProgress,
          }
          : current)
      })
      const deleteResult = await operation()
      if (deleteResult.deleted.length > 0) {
        removeConfirmedDeletes(new Set(deleteResult.deleted.map(document => document.id)))
      }
      // Rust removes the folder metadata only after every document delete succeeds.
      if (folderId && deleteResult.failures.length === 0) {
        removeConfirmedFolderTree(folderId)
      }
      const libraryRefreshFailed = !await refreshLibraryAfterMutation()
      setDocumentImport(deleteResult.selected === 0 && !folderId
        ? {
          status: 'idle',
          libraryRefreshFailed,
        }
        : {
          status: deleteResult.failures.length > 0 ? 'error' : 'deleted',
          format: 'delete-batch',
          deletingFolder: Boolean(folderId),
          deleteResult,
          libraryRefreshFailed,
        })
      return deleteResult
    } catch (err) {
      // A command-level error may follow a partial delete. Keep that error
      // visible while reconciling anything the Library can still read.
      const libraryRefreshFailed = !await refreshLibraryAfterMutation()
      setDocumentImport({
        status: 'error',
        format: 'delete-batch',
        libraryRefreshFailed,
        message: err instanceof Error ? err.message : String(err),
      })
      return null
    } finally {
      endOperation()
      unlisten?.()
    }
  }, [beginOperation, endOperation, refreshLibraryAfterMutation, removeConfirmedDeletes, removeConfirmedFolderTree])

  /** Run one bounded native delete batch and retain partial failures so the
   * selection UI can offer a retry. */
  const deleteDocuments = useCallback(async (
    documents: DocumentInfo[],
  ): Promise<UploadedDocumentDeleteBatchResult | null> => {
    const documentUrls = documents
      .filter((doc) => doc.source === 'upload')
      .map((doc) => doc.url)
    if (documentUrls.length === 0) {
      return null
    }
    return runDeleteOperation(() => deleteUploadedDocuments(documentUrls))
  }, [runDeleteOperation])

  /** Serialize folder/order writes with imports and deletion because all of them
   * refresh or mutate the same uploaded-library state. */
  const runOrganizationMutation = useCallback(async (action: () => Promise<void>) => {
    if (!beginOperation()) {
      throw new Error(LIBRARY_OPERATION_IN_PROGRESS)
    }
    try {
      await action()
    } finally {
      endOperation()
    }
  }, [beginOperation, endOperation])

  const refreshAfterFolderChange = useCallback(async () => {
    const refreshed = await refreshLibraryAfterMutation()
    setDocumentImport(current => {
      const libraryRefreshFailed = !refreshed
      return Boolean(current.libraryRefreshFailed) === libraryRefreshFailed ? current : {
        ...current,
        libraryRefreshFailed,
      }
    })
  }, [refreshLibraryAfterMutation])

  const createLibraryFolder = useCallback((parentId: string | null, name: string) => runOrganizationMutation(async () => {
    applyConfirmedFolder(await createUploadedLibraryFolder(parentId, name))
    await refreshAfterFolderChange()
  }), [applyConfirmedFolder, refreshAfterFolderChange, runOrganizationMutation])

  const renameLibraryFolder = useCallback(async (folderId: string, name: string) => {
    await runOrganizationMutation(async () => {
      applyConfirmedFolder(await renameUploadedLibraryFolder(folderId, name))
      await refreshAfterFolderChange()
    })
  }, [applyConfirmedFolder, refreshAfterFolderChange, runOrganizationMutation])

  const deleteLibraryFolder = useCallback((folderId: string) => (
    runDeleteOperation(() => deleteUploadedLibraryFolder(folderId), folderId)
  ), [runDeleteOperation])

  const moveLibraryItems = useCallback(async (documentIds: string[], folderIds: string[], folderId: string | null) => {
    await runOrganizationMutation(async () => {
      const organization = await moveUploadedLibraryItems(documentIds, folderIds, folderId)
      inventoryRead.current += 1
      setUploadedLibraryOrganization(organization)
    })
  }, [runOrganizationMutation])

  return {
    createLibraryFolder,
    cancelDocumentBatch,
    deleteDocument,
    deleteDocuments,
    deleteLibraryFolder,
    dismissDocumentImportStatus,
    discardRecognition,
    setPausedNotice,
    recognitionStatus: documentImport.message === PDF_OCR_INTERRUPTED ? documentImport : recovery ?? documentImport,
    documentImport,
    importDocumentBatch,
    importDocumentFolder,
    importDocumentPaths,
    importDocumentPhotos,
    importPastedText,
    isOperationInProgress,
    scanDocument,
    moveLibraryItems,
    operationInProgress,
    refreshUploadedLibrary,
    recognizeDocumentText,
    renameLibraryFolder,
    uploadedDocuments,
    uploadedLibraryOrganization,
    updateDocumentTitle,
  }
}
