import type { PdfOcrEngineId } from './pdfOcrEngine'
import {
  RetryIcon,
  StopIcon,
} from '../../components/icons'
import {
  Trans,
  useTranslation,
} from 'react-i18next'
import type { TFunction } from 'i18next'
import {
  useId,
  useState,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import { PdfRecognitionReview } from './PdfRecognitionReview'
import type { DocumentImportStatus } from '../../hooks/useUploadedLibrary'
import { PDF_OCR_NO_TEXT } from './recognizePdf'
import type { PdfOcrLanguage } from './tesseractOcr'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'
import {
  pdfRecognitionIssueAction,
  pdfReviewPageCount,
} from './pdfRecognitionPromptState'
import { AppSelect } from '../../components/AppSelect/AppSelect'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import './PdfRecognitionStatus.css'

/** Present the shared OCR progress, cancellation, review, and retry lifecycle. */
export function PdfRecognitionStatus({
  status,
  t,
  onCancel,
  onRecognize,
  onDone,
  onDiscard,
  onManageOcr,
  busy,
  onReview,
  onRetry,
  showDocumentTitle = false,
}: {
  status: DocumentImportStatus
  t: TFunction
  onCancel: () => void | Promise<void>
  onRecognize: (
    documentUrl: string,
    language: PdfOcrLanguage,
    issues?: NonNullable<DocumentImportStatus['recognitionIssues']>,
    engine?: PdfOcrEngineId,
  ) => void | Promise<boolean>
  onDone?: () => void
  onDiscard?: () => Promise<void>
  onManageOcr?: () => void
  busy?: boolean
  onReview?: (page: number) => void
  onRetry?: () => void
  showDocumentTitle?: boolean
}) {
  const [confirmDiscard, setConfirmDiscard] = useState(false)
  const [retryLanguage, setRetryLanguage] = useState<PdfOcrLanguage>()
  const [libraryPage, setLibraryPage] = useState<number>()
  const progress = status.recognitionProgress
  const recognizing = status.status === 'recognizing'
  const title = status.title ?? ''
  const issues = status.recognitionIssues
  const retryDocumentUrl = status.documentUrl
  const issueCount = pdfReviewPageCount(issues)
  const issueAction = pdfRecognitionIssueAction(issues)
  const percent = progress?.phase === 'recognizing' && progress.pageCount > 0
    ? Math.round(progress.pageNumber * 100 / progress.pageCount)
    : null
  let message: ReactNode = null

  if (recognizing && status.cancelRequested) {
    message = t('library.status.stoppingRecognition')
  } else if (recognizing && progress?.phase === 'recognizing') {
    const values = {
      current: progress.pageNumber,
      total: progress.pageCount,
    }
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.recognizingPage" values={{
        ...values,
        title,
      }} components={{ title: <bdi /> }} />
      : t('reader.pdf.recognizingPage', values)
  } else if (recognizing && progress?.phase === 'indexing') {
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.indexingRecognition" values={{ title }} components={{ title: <bdi /> }} />
      : t('reader.pdf.indexingRecognition')
  } else if (recognizing) {
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.preparingRecognition" values={{ title }} components={{ title: <bdi /> }} />
      : t('reader.pdf.preparingRecognition')
  } else if (status.status === 'recognized' && issueAction) {
    message = <>
      {showDocumentTitle && <bdi className="pdf-recognition-outcome-title">{title}</bdi>}
      {issues?.imageOnly ? t('reader.pdf.imageOnlyExport') : <>
        {t(issueAction === 'retry' ? 'reader.pdf.incomplete' : 'reader.pdf.finished')}
        {' '}{t('reader.pdf.partialExport')}
      </>}
    </>
  } else if (status.status === 'recognized') {
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.recognitionComplete" values={{ title }} components={{ title: <bdi /> }} />
      : t('reader.pdf.recognitionComplete')
  } else if (status.status === 'cancelled') {
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.recognitionCancelled" values={{ title }} components={{ title: <bdi /> }} />
      : t('reader.pdf.recognitionCancelled')
  } else if (status.message === PDF_OCR_INTERRUPTED) {
    message = showDocumentTitle
      ? <Trans i18nKey="library.status.recognitionInterrupted" values={{ title }} components={{ title: <bdi /> }} />
      : t('reader.pdf.recognitionInterrupted')
  } else {
    message = status.message === PDF_OCR_NO_TEXT
      ? t('library.status.recognitionNoText')
      : status.message
  }

  return (
    <div className="pdf-recognition-status">
      {retryLanguage && retryDocumentUrl && issues && status.status === 'recognized' && createPortal(
        <AppDialog title={t('library.status.retryWithTesseract')} onCancel={() => setRetryLanguage(undefined)}
          actions={<>
            <button type="button" className="app-dialog-cancel" onClick={() => setRetryLanguage(undefined)}>{t('common.cancel')}</button>
            <button type="button" className="app-dialog-submit" onClick={() => {
              setRetryLanguage(undefined)
              void onRecognize(retryDocumentUrl, retryLanguage, issues, 'tesseract')
            }}>{t('reader.pdf.retryAction')}</button>
          </>}>
          <RecognitionLanguage value={retryLanguage} onChange={setRetryLanguage} />
        </AppDialog>, document.body,
      )}
      {libraryPage && retryDocumentUrl && issues && createPortal(
        <PdfRecognitionReview documentUrl={retryDocumentUrl} initialPage={libraryPage} issues={issues}
          onClose={() => setLibraryPage(undefined)} />, document.body,
      )}
      {(message || recognizing) && <div className="pdf-recognition-status-row">
        <span className="pdf-recognition-message" role={showDocumentTitle ? undefined : 'status'}
          aria-live={percent !== null && !status.cancelRequested ? 'off' : undefined}>
          {recognizing && percent === null && <span className="spinner" aria-hidden="true" />}
          {message}
          {status.retrySummary && <> {t('reader.pdf.retrySummary', status.retrySummary)}</>}
        </span>
        {recognizing && progress?.phase !== 'indexing' && (
          <button
            type="button"
            className="job-cancel-button"
            disabled={status.cancelRequested}
            onClick={() => void onCancel()}
          >
            <StopIcon />
            {t('common.cancel')}
          </button>
        )}
      </div>}
      {status.message === PDF_OCR_INTERRUPTED && retryDocumentUrl && onDiscard && <>
        <div className="pdf-recognition-actions">
          <button type="button" className="pdf-recognition-action pdf-recognition-action-primary" disabled={busy}
            onClick={onManageOcr ?? (() => void onRecognize(retryDocumentUrl, status.recognitionLanguage ?? 'eng', undefined, status.recognitionEngine))}>
            {t(onManageOcr ? 'reader.pdf.manageOcrModels' : 'library.status.resumeRecognition')}
          </button>
          <button type="button" className="pdf-recognition-action" disabled={busy} onClick={() => setConfirmDiscard(true)}>
            {t('library.status.discardProgress')}
          </button>
        </div>
        {status.discardFailed && <span role="alert">{t('library.status.discardFailed')}</span>}
        {confirmDiscard && createPortal(
          <AppDialog title={t('library.status.discardProgress')} description={t('library.status.discardConfirm')}
            onCancel={() => setConfirmDiscard(false)}
            actions={<>
              <button type="button" className="app-dialog-cancel" onClick={() => setConfirmDiscard(false)}>
                {t('common.cancel')}
              </button>
              <button type="button" className="app-dialog-danger" disabled={busy} onClick={() => {
                setConfirmDiscard(false)
                void onDiscard()
              }}>{t('library.status.discardProgress')}</button>
            </>} />, document.body,
        )}
      </>}
      {recognizing && percent !== null && (
        <div className="pdf-recognition-progress" role="progressbar"
          aria-label={t('library.status.recognitionProgressLabel')}
          aria-valuenow={percent}
          data-progress-sweeping={!status.cancelRequested && percent < 100 ? '' : undefined}>
          <span style={{ width: percent + '%' }} />
        </div>
      )}
      {!recognizing && issueCount > 0 && issues && (
        <div className="pdf-recognition-review">
          <details className="pdf-recognition-issues">
            <summary>{t('library.status.recognitionPagesToReview', { count: issueCount })}</summary>
            <ul>
              {([
                ['recognitionFailedPages', issues.failedPages],
                ['recognitionUnrecognizedPages', issues.unrecognizedPages],
                ['recognitionLowConfidencePages', issues.lowConfidencePages],
              ] as const).map(([key, pages]) => pages.length > 0 && (
                <li key={key}>{t(`library.status.${key}`)}{' '}
                  {retryDocumentUrl && status.status === 'recognized'
                    ? pages.map(page => <button key={page} type="button" onClick={() => (onReview ?? setLibraryPage)(page)}
                      aria-label={t('reader.pdf.reviewPage', { page })}>{page}</button>)
                    : pages.join(', ')}
                </li>
              ))}
            </ul>
          </details>
          {retryDocumentUrl && status.status === 'recognized' && (
            <div className="pdf-recognition-actions">
              {onDone && <button type="button" className="pdf-recognition-action pdf-recognition-action-primary" onClick={onDone}>
                {t('common.done')}
              </button>}
              <button type="button" className="pdf-recognition-action pdf-recognition-again" onClick={onRetry ?? (() => setRetryLanguage(status.recognitionLanguage ?? 'eng'))}>
                <RetryIcon />
                {t(onRetry ? 'reader.pdf.retryPages' : 'library.status.retryWithTesseract')}
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

export function RecognitionLanguage({ value, disabled, onChange }: {
  value: PdfOcrLanguage
  disabled?: boolean
  onChange: (language: PdfOcrLanguage) => void
}) {
  const { t } = useTranslation()
  const labelId = useId()
  return (
    <>
      <span id={labelId}>{t('reader.pdf.textLanguage')}</span>
      <AppSelect
        value={value}
        ariaLabelledBy={labelId}
        disabled={disabled}
        options={[
          {
            value: 'eng',
            label: t('library.scanSetup.english'),
          },
          {
            value: 'ara',
            label: t('library.scanSetup.arabic'),
          },
        ]}
        onChange={(value) => onChange(value as PdfOcrLanguage)}
      />
    </>
  )
}
