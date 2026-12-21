import { imageIssueReason } from '../../viewers/imageIssues'
import {
  Trans,
  useTranslation,
} from 'react-i18next'
import type { TFunction } from 'i18next'
import {
  useEffect,
  useState,
  type ReactNode,
} from 'react'
import type { AuthorGroup } from '../../hooks/useDocumentFilters'
import {
  isDocumentBatchImportFormat,
  libraryNoticeTone,
  shouldAutoDismissDocumentImport,
  type DocumentImportStatus,
} from '../../hooks/useUploadedLibrary'
import { StopIcon } from '../icons'
import { PDF_OCR_INTERRUPTED } from '../../pdf/ocr/pdfRecognitionJob'
import { PdfRecognitionStatus } from '../../pdf/ocr/PdfRecognitionStatus'
import type { PdfOcrLanguage } from '../../pdf/ocr/tesseractOcr'
import type { DocumentInfo } from '../../types/search'
import type {
  UploadedDocumentDeleteBatchResult,
  UploadedDocumentImportStage,
  UploadedLibraryOrganization,
} from '../../uploads/DocumentUploads'
import { formatStorageSize } from '../../utils/formatUtils'
import { isMobileUserAgent } from '../../utils/platform'
import { DocumentsPanel } from '../DocumentsPanel/DocumentsPanel'
import { DocumentInfoDialog } from '../DocumentInfoDialog/DocumentInfoDialog'
import { PasteTextDialog } from '../PasteTextDialog/PasteTextDialog'
import { documentDropAction } from './documentDrop'

const IMPORT_STAGE_KEYS = {
  detectingFormat: 'library.status.importStage.detectingFormat',
  readingFile: 'library.status.importStage.readingFile',
  preparingDocument: 'library.status.importStage.preparingDocument',
  preparingBook: 'library.status.importStage.preparingBook',
  storingDocument: 'library.status.importStage.storingDocument',
  extractingPdfText: 'library.status.importStage.extractingPdfText',
} as const satisfies Record<UploadedDocumentImportStage, string>

interface LibraryTabProps {
  allDocuments: DocumentInfo[]
  audioSavedOnly: boolean
  bookmarkedDocumentUrls: ReadonlySet<string>
  collapsedAuthors: Set<string>
  docFilterLower: string
  documentFilter: string
  documentImport: DocumentImportStatus
  operationBusy: boolean
  documentScannerSupported: boolean
  documentPhotoImportSupported: boolean
  documentOpening: boolean
  documentsLoading: boolean
  groupedDocs: AuthorGroup[]
  libraryOrganization: UploadedLibraryOrganization
  manageEditorOpen: boolean
  onManageEditorOpenChange: (open: boolean) => void
  openingDocumentUrl?: string
  savedAudiobookDocumentUrls: ReadonlySet<string>
  showDocuments: boolean
  onAudioSavedOnlyChange: (enabled: boolean) => void
  onCreateLibraryFolder: (parentId: string | null, name: string) => void | Promise<void>
  onDeleteDocument: (doc: DocumentInfo) => void | Promise<void>
  onDeleteDocuments: (docs: DocumentInfo[]) => Promise<UploadedDocumentDeleteBatchResult | null>
  onDeleteLibraryFolder: (folderId: string) => Promise<UploadedDocumentDeleteBatchResult | null>
  onDismissDocumentImportStatus: () => void
  onManageOcr?: () => void
  onDiscardRecognition: () => Promise<void>
  onNoticePause: (paused: boolean) => void
  onFilterChange: (value: string) => void
  onCancelDocumentBatch: () => void | Promise<void>
  onImportDocumentBatch: () => void | Promise<void>
  onImportDocumentFolder: () => void | Promise<void>
  onImportDocumentPaths: (paths: string[]) => void | Promise<void>
  onImportDocumentPhotos: () => void | Promise<void>
  onImportPastedText: (title: string, text: string) => Promise<void>
  onScanDocument: () => void | Promise<void>
  onMoveLibraryItems: (documentIds: string[], folderIds: string[], folderId: string | null) => void | Promise<void>
  onRecognizeDocument: (
    documentUrl: string,
    language?: PdfOcrLanguage,
    improveIssues?: DocumentImportStatus['recognitionIssues'],
  ) => void | Promise<boolean>
  onRenameLibraryFolder: (folderId: string, name: string) => void | Promise<void>
  onToggleAuthor: (author: string) => void
  onToggleShow: () => void
  onUpdateDocumentTitle: (documentUrl: string, title: string) => Promise<void>
  onViewAudiobooks: () => void
  onViewDocument: (url: string) => void | Promise<void>
}

export function LibraryTab({
  allDocuments,
  audioSavedOnly,
  bookmarkedDocumentUrls,
  collapsedAuthors,
  docFilterLower,
  documentFilter,
  documentImport,
  operationBusy,
  documentScannerSupported,
  documentPhotoImportSupported,
  documentOpening,
  documentsLoading,
  groupedDocs,
  libraryOrganization,
  manageEditorOpen,
  onManageEditorOpenChange,
  openingDocumentUrl,
  savedAudiobookDocumentUrls,
  showDocuments,
  onAudioSavedOnlyChange,
  onCreateLibraryFolder,
  onDeleteDocument,
  onDeleteDocuments,
  onDeleteLibraryFolder,
  onDismissDocumentImportStatus,
  onDiscardRecognition,
  onManageOcr,
  onNoticePause,
  onFilterChange,
  onCancelDocumentBatch,
  onImportDocumentBatch,
  onImportDocumentFolder,
  onImportDocumentPaths,
  onImportDocumentPhotos,
  onImportPastedText,
  onScanDocument,
  onMoveLibraryItems,
  onRecognizeDocument,
  onRenameLibraryFolder,
  onToggleAuthor,
  onToggleShow,
  onUpdateDocumentTitle,
  onViewAudiobooks,
  onViewDocument,
}: LibraryTabProps) {
  const { t } = useTranslation()
  const [infoDocument, setInfoDocument] = useState<DocumentInfo | null>(null)
  const [pasteTextOpen, setPasteTextOpen] = useState(false)
  const [dropActive, setDropActive] = useState(false)
  const operationMessage = documentImportStatusMessage(
    documentImport,
    t,
    onCancelDocumentBatch,
    onRecognizeDocument,
    allDocuments,
    {
      onDiscard: onDiscardRecognition,
      busy: operationBusy,
      onManageOcr,
    },
  )
  const statusMessage = documentImport.libraryRefreshFailed
    ? <>{operationMessage}<p>{t('library.status.refreshFailed')}</p></>
    : operationMessage
  const folderImportSupported = !isMobileUserAgent()

  /** Tauri owns filesystem authorization for native drops; React only provides
   * immediate feedback and forwards the already-scoped paths to the batch API. */
  useEffect(() => {
    if (!folderImportSupported || infoDocument || pasteTextOpen || !('__TAURI_INTERNALS__' in window)) {
      setDropActive(false)
      return
    }
    let disposed = false
    let unlisten: (() => void) | undefined
    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) => getCurrentWebview().onDragDropEvent(({ payload }) => {
        const action = documentDropAction(payload, operationBusy)
        setDropActive(action.active)
        if (action.paths) {
          void onImportDocumentPaths(action.paths)
        }
      }))
      .then((stop) => {
        if (disposed) {
          stop()
        } else {
          unlisten = stop
        }
      })
      .catch((error) => console.warn('Unable to listen for document drops:', error))
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [folderImportSupported, infoDocument, onImportDocumentPaths, operationBusy, pasteTextOpen])

  return (
    <section className="tab-panel" role="tabpanel" aria-label={t('library.tabLabel')} data-tab="library">
      <DocumentsPanel
        documentsLoading={documentsLoading}
        showDocuments={showDocuments}
        allDocuments={allDocuments}
        audioSavedOnly={audioSavedOnly}
        bookmarkedDocumentUrls={bookmarkedDocumentUrls}
        documentFilter={documentFilter}
        groupedDocs={groupedDocs}
        docFilterLower={docFilterLower}
        importOptions={[
          {
            id: 'batch',
            label: t('library.import.files'),
            detail: t('library.import.filesDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'batch'
              ? t('library.import.importingBatch')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentBatch,
          },
          {
            id: 'paste',
            label: t('library.import.pasteText'),
            detail: t('library.import.pasteTextDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'paste'
              ? t('library.pasteText.saving')
              : undefined,
            disabled: operationBusy,
            onSelect: () => setPasteTextOpen(true),
          },
          ...(folderImportSupported ? [{
            id: 'folder',
            label: t('library.import.folder'),
            detail: t('library.import.folderDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'folder'
              ? t('library.import.importingFolder')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentFolder,
          }] : []),
          ...(documentScannerSupported ? [{
            id: 'scan',
            label: t('library.import.scanPages'),
            detail: t('library.import.scanPagesDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'scan'
              ? t('library.import.scanningPages')
              : undefined,
            disabled: operationBusy,
            onSelect: onScanDocument,
          }] : []),
          ...(documentPhotoImportSupported ? [{
            id: 'photos',
            label: t('library.import.photos'),
            detail: t('library.import.photosDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'photos'
              ? t('library.import.importingPhotos')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentPhotos,
          }] : []),
          // { id: 'pdf', label: 'PDF', detail: 'Import PDFs when text extraction support lands', future: true },
        ]}
        importStatuses={statusMessage ? [{
          status: libraryNoticeTone(documentImport),
          onPause: shouldAutoDismissDocumentImport(documentImport) ? onNoticePause : undefined,
          message: statusMessage,
          manageContext: documentImport.format === 'delete-batch',
          onDismiss: operationBusy || documentImport.message === PDF_OCR_INTERRUPTED ? undefined : onDismissDocumentImportStatus,
        }] : []}
        libraryOperationBusy={operationBusy}
        libraryOrganization={libraryOrganization}
        manageEditorOpen={manageEditorOpen}
        onManageEditorOpenChange={onManageEditorOpenChange}
        documentOpening={documentOpening}
        openingDocumentUrl={openingDocumentUrl}
        savedAudiobookDocumentUrls={savedAudiobookDocumentUrls}
        collapsedAuthors={collapsedAuthors}
        onToggleShow={onToggleShow}
        onFilterChange={onFilterChange}
        onAudioSavedOnlyChange={onAudioSavedOnlyChange}
        onCreateLibraryFolder={onCreateLibraryFolder}
        onDeleteDocument={onDeleteDocument}
        onDeleteDocuments={onDeleteDocuments}
        onDeleteLibraryFolder={onDeleteLibraryFolder}
        onMoveLibraryItems={onMoveLibraryItems}
        onRenameLibraryFolder={onRenameLibraryFolder}
        onToggleAuthor={onToggleAuthor}
        onViewAudiobooks={onViewAudiobooks}
        onViewDocumentInfo={setInfoDocument}
        onViewDocument={onViewDocument}
      />
      {infoDocument && (
        <DocumentInfoDialog
          document={infoDocument}
          onCancel={() => setInfoDocument(null)}
          onSave={async (document, title) => {
            await onUpdateDocumentTitle(document.url, title)
          }}
        />
      )}
      {pasteTextOpen && (
        <PasteTextDialog
          onCancel={() => setPasteTextOpen(false)}
          onSubmit={async (title, text) => {
            await onImportPastedText(title, text)
            setPasteTextOpen(false)
          }}
        />
      )}
      {dropActive && (
        <div className="document-drop-overlay" role="status" aria-live="polite" aria-atomic="true">
          <div className="document-drop-card">
            <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
              <path d="M12 3v12m0 0 4-4m-4 4-4-4M5 19h14" />
            </svg>
            <strong>{t(operationBusy ? 'library.import.dropUnavailable' : 'library.import.dropTitle')}</strong>
            {!operationBusy && <span>{t('library.import.filesDetail')}</span>}
          </div>
        </div>
      )}
    </section>
  )
}

/** Render semantic upload state where translations and bidi isolation are available. */
function documentImportStatusMessage(
  status: DocumentImportStatus,
  t: TFunction,
  onCancelBatch: () => void | Promise<void>,
  onRecognizeDocument: (
    documentUrl: string,
    language?: PdfOcrLanguage,
    improveIssues?: DocumentImportStatus['recognitionIssues'],
  ) => void | Promise<boolean>,
  documents: DocumentInfo[],
  recovery: {
    onDiscard: () => Promise<void>
    busy: boolean
    onManageOcr?: () => void
  },
): ReactNode {
  if (status.status === 'idle') {
    return null
  }
  if (status.status === 'error' && status.format !== 'pdf-ocr' && !status.deleteResult && !status.batchResult) {
    const deleting = status.format === 'delete-batch' || !status.format
    return <>
      <strong>{t(deleting ? 'library.status.deleteError' : 'library.status.importError')}</strong>
      {status.message && <bdi className="document-batch-detail">{status.message}</bdi>}
    </>
  }
  if (status.format === 'delete-batch') {
    return <DocumentBatchDeleteStatus status={status} t={t} documents={documents} />
  }
  if (status.format === 'pdf-ocr') {
    return <PdfRecognitionStatus key={status.documentUrl}
      status={status}
      t={t}
      onCancel={onCancelBatch}
      onRecognize={onRecognizeDocument}
      {...recovery}
      showDocumentTitle
    />
  }
  if (isDocumentBatchImportFormat(status.format)) {
    return <DocumentBatchImportStatus status={status} t={t} onCancel={onCancelBatch} />
  }
  if (status.status === 'cancelled') {
    return t('library.status.cancelled')
  }
  if (status.status === 'importing' && status.format === 'paste') {
    return <><Activity />{t('library.pasteText.saving')}</>
  }

  const title = status.title ?? ''
  if (status.status === 'imported') {
    return <Trans i18nKey="library.status.imported" values={{ title }} components={{ title: <bdi /> }} />
  }
  if (status.status === 'deleting') {
    return <><Activity /><Trans i18nKey="library.status.deleting" values={{ title }} components={{ title: <bdi /> }} /></>
  }

  const storage = formatStorageSize(status.bytesFreed)
  return storage
    ? <Trans i18nKey="library.status.deletedWithStorage" values={{
      title,
      storage: '\u2066' + storage + '\u2069',
    }} components={{ title: <bdi /> }} />
    : <Trans i18nKey="library.status.deleted" values={{ title }} components={{ title: <bdi /> }} />
}

function Activity() {
  return <span className="spinner document-batch-spinner" aria-hidden="true" />
}

function FileMeter({ processed, total, label }: {
  processed: number
  total: number
  label: string
}) {
  return (
    <div className="document-batch-progress" role="progressbar" aria-label={label}
      aria-valuemin={0} aria-valuemax={total} aria-valuenow={processed}
      data-progress-sweeping={processed < total ? '' : undefined}>
      <span style={{ width: (processed / total) * 100 + '%' }} />
    </div>
  )
}

/** Present native delete progress and retain readable titles for partial failures. */
function DocumentBatchDeleteStatus({
  status,
  t,
  documents,
}: {
  status: DocumentImportStatus
  t: TFunction
  documents: DocumentInfo[]
}) {
  const progress = status.deleteProgress
  const result = status.deleteResult
  const failures = result?.failures ?? []
  const deleting = status.status === 'deleting'
  const total = progress?.total ?? 0
  const processed = progress?.processed ?? 0
  const storage = formatStorageSize(result?.bytesFreed)
  const deleted = result?.deleted.length ?? 0
  const documentsLabel = (count: number) => t('search.scope.documentCount', { count })
  const titles = new Map(documents.map(doc => [doc.url, doc.title]))
  const title = progress?.documentUrl && titles.get(progress.documentUrl)
  const updating = total > 0 && processed === total
  const meter = total > 1 && !updating
  let message: string | undefined
  if (deleting) {
    if (updating) {
      message = t('library.status.refreshing')
    } else if (status.deletingFolder && !meter) {
      message = t('library.status.deletingFolder')
    } else if (meter) {
      message = t('library.status.deleteBatchProgress', {
        processed,
        total,
      })
    } else {
      message = t(total ? 'library.status.deleteSingle' : 'library.status.preparingDeleteBatch')
    }
  } else if (result) {
    message = [
      status.deletingFolder && t(failures.length ? 'library.status.folderKept' : 'library.status.folderDeleted'),
      deleted && t('library.status.deleteBatchComplete', { documents: documentsLabel(deleted) }),
      failures.length && (deleted ? t('library.status.failed', { count: failures.length })
        : t('library.status.deleteFailed', { documents: documentsLabel(failures.length) })),
      storage && t('library.status.freed', { storage: '\u2066' + storage + '\u2069' }),
    ].filter(Boolean).join(' · ')
  }

  return (
    <div className="document-batch-status">
      <div>
        {deleting && !meter && <Activity />}
        <strong>{deleting && meter && status.deletingFolder && <>{t('library.status.deletingFolder')} · </>}{message}</strong>
        {deleting && title && <bdi className="document-batch-detail">{title}</bdi>}
      </div>
      {deleting && meter && <FileMeter processed={processed} total={total}
        label={t('library.status.deleteBatchProgressLabel')} />}
      {failures.length > 0 && (
        <details className="document-batch-failures">
          <summary>{t('library.status.failedDeletes')}</summary>
          <ul>
            {failures.map((failure) => (
              <li key={failure.documentUrl}>
                <bdi>{titles.get(failure.documentUrl) ?? failure.documentUrl}</bdi>:{' '}
                <span dir="auto">{failure.error}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  )
}

/** Keep the long-running batch status in the existing library status row while
 * exposing determinate counts, cooperative cancellation, and per-file errors. */
function DocumentBatchImportStatus({
  status,
  t,
  onCancel,
}: {
  status: DocumentImportStatus
  t: TFunction
  onCancel: () => void | Promise<void>
}) {
  const progress = status.batchProgress
  const result = status.batchResult
  const failures = result?.failures ?? []
  const alreadyInLibrary = result?.alreadyInLibrary ?? []
  const imageWarnings = (result?.imported ?? []).filter((document) =>
    Object.values(document.importImageWarnings ?? {}).some((count) => count > 0),
  )
  const imageWarningCount = imageWarnings
    .flatMap((document) => Object.values(document.importImageWarnings ?? {}))
    .reduce((total, count) => total + count, 0)
  const formattingWarnings = (result?.imported ?? []).filter((document) =>
    (document.sourceFormatting?.warnings.length ?? 0) > 0,
  )
  const added = Math.max(0, (result?.imported.length ?? 0) - alreadyInLibrary.length)
  const singleDuplicate = alreadyInLibrary.length === 1 && !added && !failures.length && !result?.cancelled
  const importing = status.status === 'importing'
  const total = progress?.total ?? 0
  const processed = progress?.processed ?? 0
  const pdf = progress?.pdf
  const meter = importing && !pdf && !status.refreshing && !status.cancelRequested && total > 1
  const stage = progress?.stage && !pdf ? t(IMPORT_STAGE_KEYS[progress.stage]) : null
  const countLabel = (count: number) => t('search.scope.documentCount', { count })
  let message: ReactNode
  if (importing && status.refreshing) {
    message = t('library.status.refreshing')
  } else if (importing && status.cancelRequested) {
    message = t(pdf || !total ? 'library.status.stopping' : 'library.status.stoppingBatch')
  } else if (importing && pdf) {
    message = t('library.status.pdfProgress', {
      current: pdf.current,
      total: pdf.total,
    })
  } else if (importing && total) {
    message = total === 1 ? t('library.status.singleImport')
      : t('library.status.batchProgress', {
        processed,
        total,
      })
  } else if (importing) {
    message = t(status.format === 'scan'
      ? 'library.status.capturingPages'
      : status.format === 'photos'
        ? 'library.status.preparingPhotos'
        : status.format === 'drop'
          ? 'library.status.preparingDrop'
          : status.format === 'open'
            ? 'library.status.preparingOpen'
            : status.format === 'folder' ? 'library.status.preparingFolder' : 'library.status.preparingBatch')
  } else if (singleDuplicate) {
    message = <>{t('library.status.alreadyPresent')} · <bdi>{alreadyInLibrary[0]}</bdi></>
  } else if (result) {
    message = [
      result.cancelled && t('library.status.batchCancelled'),
      added && t('library.status.batchComplete', { documents: countLabel(added) }),
      alreadyInLibrary.length && t('library.status.duplicates', { count: alreadyInLibrary.length }),
      failures.length && (added || alreadyInLibrary.length ? t('library.status.failed', { count: failures.length })
        : t('library.status.importFailed', { documents: countLabel(failures.length) })),
    ].filter(Boolean).join(' · ') || t('library.status.batchNoChanges')
  } else {
    message = t('library.status.cancelled')
  }

  return (
    <div className="document-batch-status">
      <div className="document-batch-status-row">
        <div className="document-batch-status-message">
          {importing && !meter && <Activity />}
          <strong>{message}</strong>
          {importing && !status.refreshing && !status.cancelRequested && <>
            {status.finishingSaved && pdf && <span className="document-batch-detail">{t('library.status.finishingSaved')}</span>}
            {progress?.fileName && <span className="document-batch-detail" aria-live="off">
              <bdi>{progress.fileName}</bdi>
              {stage && <span key={progress.stage} className="document-batch-stage"> · {stage}</span>}
              {pdf?.page && <> · {t('library.status.pageProgress', {
                current: pdf.page,
                total: pdf.pages,
              })}</>}
            </span>}
          </>}
        </div>
        {importing && !status.refreshing && (
          <button type="button" className="job-cancel-button" disabled={status.cancelRequested}
            onClick={() => void onCancel()}>
            <StopIcon />
            {t('common.cancel')}
          </button>
        )}
      </div>
      {status.recognitionDeferred && <span>{t('library.status.recognitionDeferred')}</span>}
      {importing && status.cancelError !== undefined && <div role="alert">
        {t('library.status.cancelFailed')} {status.cancelError && <bdi>{status.cancelError}</bdi>}
      </div>}
      {meter && <FileMeter processed={processed} total={total} label={t('library.status.batchProgressLabel')} />}
      {failures.length > 0 && (
        <details className="document-batch-failures">
          <summary>{t('library.status.failedFiles')}</summary>
          <ul>
            {failures.map((failure, index) => (
              <li key={`${failure.fileName}-${index}`}>
                <bdi>{failure.fileName}</bdi>: <span dir="auto">{failure.error}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
      {imageWarnings.length > 0 && (
        <details className="document-batch-failures">
          <summary>{t('imageIssues.summary', { count: imageWarningCount })}</summary>
          <ul>
            {imageWarnings.map((document) => (
              <li key={document.id}>
                <bdi>{document.originalFileName ?? document.title}</bdi>: {' '}
                {Object.entries(document.importImageWarnings ?? {}).map(([reason, count]) => `${imageIssueReason(reason, t)} (${count})`).join('; ')}
              </li>
            ))}
          </ul>
        </details>
      )}
      {formattingWarnings.length > 0 && (
        <details className="document-batch-failures">
          <summary>{t('library.status.sourceFormattingWarnings')}</summary>
          <p>{t('library.status.sourceFormattingWarning')}</p>
          <ul>
            {formattingWarnings.slice(0, 10).map((document) => (
              <li key={document.id}><bdi>{document.originalFileName ?? document.title}</bdi></li>
            ))}
          </ul>
          {formattingWarnings.length > 10 && (
            <p>{t('library.status.sourceFormattingMore', { count: formattingWarnings.length - 10 })}</p>
          )}
        </details>
      )}
      {!singleDuplicate && alreadyInLibrary.length > 0 && (
        <details className="document-batch-existing">
          <summary>{t('library.status.alreadyInLibraryFiles')}</summary>
          <ul>
            {alreadyInLibrary.map((fileName, index) => (
              <li key={`${fileName}-${index}`}><bdi>{fileName}</bdi></li>
            ))}
          </ul>
        </details>
      )}
    </div>
  )
}
