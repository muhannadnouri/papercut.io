import {
  useState,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import { AppDialog } from '../AppDialog/AppDialog'
import {
  Trans,
  useTranslation,
} from 'react-i18next'
import type { TFunction } from 'i18next'
import { imageIssueReason } from '../../viewers/imageIssues'
import {
  hasFormattingWarnings,
  hasImageWarnings,
  isDocumentBatchImportFormat,
  type DocumentBatchImportFormat,
  type DocumentImportStatus,
} from '../../hooks/libraryOperationStatus'
import { StopIcon } from '../icons'
import {
  PdfRecognitionStatus,
  type PdfRecognitionHandler,
} from '../../pdf/ocr/PdfRecognitionStatus'
import type { DocumentInfo } from '../../types/search'
import type { UploadedDocumentImportStage } from '../../uploads/DocumentUploads'
import { formatStorageSize } from '../../utils/formatUtils'

const IMPORT_PREPARATION_KEYS = {
  scan: 'library.status.capturingPages',
  photos: 'library.status.preparingPhotos',
  drop: 'library.status.preparingDrop',
  open: 'library.status.preparingOpen',
  folder: 'library.status.preparingFolder',
  batch: 'library.status.preparingBatch',
} as const satisfies Record<DocumentBatchImportFormat, string>

const IMPORT_STAGE_KEYS = {
  detectingFormat: 'library.status.importStage.detectingFormat',
  readingFile: 'library.status.importStage.readingFile',
  preparingDocument: 'library.status.importStage.preparingDocument',
  preparingBook: 'library.status.importStage.preparingBook',
  storingDocument: 'library.status.importStage.storingDocument',
  extractingPdfText: 'library.status.importStage.extractingPdfText',
} as const satisfies Record<UploadedDocumentImportStage, string>

/** Render semantic upload state where translations and bidi isolation are available. */
export function LibraryOperationStatus({
  status,
  onCancelBatch,
  onRecognizeDocument,
  documents,
  onReviewPending,
  ...recovery
}: {
  status: DocumentImportStatus
  onCancelBatch: () => void | Promise<void>
  onReviewPending: () => void
  onRecognizeDocument: PdfRecognitionHandler
  documents: DocumentInfo[]
  onDiscard: () => Promise<void>
  busy: boolean
  onManageOcr?: () => void
}) {
  const { t } = useTranslation()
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
    return <DocumentBatchImportStatus format={status.format} status={status} t={t}
      onCancel={onCancelBatch} onReviewPending={onReviewPending} />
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

/** Count completed files across the batch. PDF preparation has its own
 * activity indicator so a new stage cannot reset file progress. */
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
  const showDeleteProgress = total > 1 && !updating
  let message: string | undefined
  if (deleting) {
    if (updating) {
      message = t('library.status.refreshing')
    } else if (status.deletingFolder && !showDeleteProgress) {
      message = t('library.status.deletingFolder')
    } else if (showDeleteProgress) {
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
        {deleting && !showDeleteProgress && <Activity />}
        <strong>{deleting && showDeleteProgress && status.deletingFolder && <>{t('library.status.deletingFolder')} · </>}{message}</strong>
        {deleting && title && <bdi className="document-batch-detail">{title}</bdi>}
      </div>
      {deleting && showDeleteProgress && <FileMeter processed={processed} total={total}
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
  format,
  status,
  t,
  onCancel,
  onReviewPending,
}: {
  onReviewPending: () => void
  format: DocumentBatchImportFormat
  status: DocumentImportStatus
  t: TFunction
  onCancel: () => void | Promise<void>
}) {
  const [confirmScan, setConfirmScan] = useState(false)
  const progress = status.batchProgress
  const result = status.batchResult
  const failures = result?.failures ?? []
  const alreadyInLibrary = result?.alreadyInLibrary ?? []
  const imageWarnings = (result?.imported ?? []).filter(hasImageWarnings)
  const imageWarningCount = imageWarnings
    .flatMap((document) => Object.values(document.importImageWarnings ?? {}))
    .reduce((total, count) => total + count, 0)
  const formattingWarnings = (result?.imported ?? []).filter(hasFormattingWarnings)
  const added = Math.max(0, (result?.imported.length ?? 0) - alreadyInLibrary.length)
  const singleDuplicate = alreadyInLibrary.length === 1 && !added && !failures.length && !result?.cancelled
  const importing = status.status === 'importing'
  const total = progress?.total ?? 0
  const processed = progress?.processed ?? 0
  const pdf = progress?.pdf
  const isRefreshing = importing && status.refreshing
  const isStopping = importing && status.cancelRequested
  const showFileDetails = importing && !isRefreshing && !isStopping
  const showFileProgress = showFileDetails && !pdf && total > 1
  const stage = progress?.stage && !pdf ? t(IMPORT_STAGE_KEYS[progress.stage]) : null
  const countLabel = (count: number) => t('search.scope.documentCount', { count })
  let message: ReactNode
  if (isRefreshing) {
    message = t('library.status.refreshing')
  } else if (isStopping) {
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
    message = t(IMPORT_PREPARATION_KEYS[format])
  } else if (format === 'scan' && added === 1 && !failures.length) {
    message = t('library.status.scanSaved')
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
          {importing && !showFileProgress && <Activity />}
          <strong>{message}</strong>
          {showFileDetails && <>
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
        {importing && !isRefreshing && (
          <button type="button" className="job-cancel-button" disabled={status.cancelRequested}
            onClick={() => format === 'scan' ? setConfirmScan(true) : void onCancel()}>
            <StopIcon />
            {t('common.cancel')}
          </button>
        )}
      </div>
      {confirmScan && format === 'scan' && showFileDetails && createPortal(
        <AppDialog title={t('library.status.cancelScanTitle')} description={t('library.status.cancelScanDescription')}
          onCancel={() => setConfirmScan(false)}
          actions={<>
            <button type="button" className="app-dialog-cancel" onClick={() => setConfirmScan(false)}>
              {t('library.status.keepScan')}
            </button>
            <button type="button" className="app-dialog-danger" onClick={() => {
              setConfirmScan(false)
              void onCancel()
            }}>{t('library.status.stopScanImport')}</button>
          </>} />, document.body,
      )}
      {status.recognitionDeferred && <>
        <span>{t('library.status.recognitionDeferred')}</span>
        <div className="pdf-recognition-actions">
          <button type="button" className="pdf-recognition-action pdf-recognition-action-primary" onClick={onReviewPending}>
            {t('library.status.reviewPending')}
          </button>
        </div>
      </>}
      {importing && status.cancelError !== undefined && <div role="alert">
        {t('library.status.cancelFailed')} {status.cancelError && <bdi>{status.cancelError}</bdi>}
      </div>}
      {showFileProgress && <FileMeter processed={processed} total={total} label={t('library.status.batchProgressLabel')} />}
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
