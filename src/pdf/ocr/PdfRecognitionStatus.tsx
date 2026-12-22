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
import type { DocumentImportStatus } from '../../hooks/libraryOperationStatus'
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

export type PdfRecognitionHandler = (
  documentUrl: string,
  language: PdfOcrLanguage,
  improveIssues?: DocumentImportStatus['recognitionIssues'],
  engine?: PdfOcrEngineId,
  intent?: 'resume',
) => void | Promise<boolean>

/** Present the shared OCR progress, cancellation, review, and retry lifecycle. */
export function PdfRecognitionStatus({
  status,
  t,
  onCancel,
  onRecognize,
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
  onRecognize: PdfRecognitionHandler
  onDiscard?: () => Promise<void>
  onManageOcr?: () => void
  busy?: boolean
  onReview?: () => void
  onRetry?: () => void
  showDocumentTitle?: boolean
}) {
  const { i18n } = useTranslation()
  const [confirmDiscard, setConfirmDiscard] = useState(false)
  const [retryLanguage, setRetryLanguage] = useState<PdfOcrLanguage>()
  const [reviewOpen, setReviewOpen] = useState(false)
  const progress = status.recognitionProgress
  const recognizing = status.status === 'recognizing'
  const title = status.title ?? ''
  const issues = status.recognitionIssues
  const retryDocumentUrl = status.documentUrl
  const issueCount = pdfReviewPageCount(issues)
  const issueAction = pdfRecognitionIssueAction(issues)
  const canReview = status.status === 'recognized' && retryDocumentUrl && issueCount > 0
  const failuresOnly = issues?.failedPages.length === issueCount
  const uncertainOnly = issues?.lowConfidencePages.length === issueCount
  const singlePage = issues?.failedPages[0] ?? issues?.unrecognizedPages[0] ?? issues?.lowConfidencePages[0]
  const percent = progress?.phase === 'recognizing' && progress.targets && progress.targets > 1 &&
    progress.completed !== undefined && progress.completed < progress.targets
    ? Math.floor(progress.completed * 100 / progress.targets)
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
  } else if (status.status === 'recognized' && (issueAction || issues?.imageOnly)) {
    message = <>
      {showDocumentTitle && <bdi className="pdf-recognition-outcome-title">{title}</bdi>}
      {issues?.imageOnly ? t('reader.pdf.imageOnlyExport') : <>
        {t(issueAction === 'retry' ? 'reader.pdf.incomplete' : 'reader.pdf.finished')}
        {uncertainOnly && issueCount > 0 && <> {issueCount === 1
          ? t('reader.pdf.partialExport') : t('reader.pdf.uncertainPages', { count: issueCount })}</>}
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
        <AppDialog title={t('library.status.retryWithTesseract')}
          description={t('reader.pdf.retryScope', { count: issueCount })} onCancel={() => setRetryLanguage(undefined)}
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
      {reviewOpen && canReview && retryDocumentUrl && issues && createPortal(
        <PdfRecognitionReview documentUrl={retryDocumentUrl} issues={issues}
          onClose={() => setReviewOpen(false)} />, document.body,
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
      {status.resumeFailed && <span role="alert">{t('library.status.resumeFailed')}</span>}
      {status.message === PDF_OCR_INTERRUPTED && retryDocumentUrl && onDiscard && <>
        <div className="pdf-recognition-actions">
          <button type="button" className="pdf-recognition-action pdf-recognition-action-primary" disabled={busy}
            onClick={onManageOcr ?? (() => void onRecognize(retryDocumentUrl, status.recognitionLanguage ?? 'eng', undefined, status.recognitionEngine, 'resume'))}>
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
          {(!canReview || !uncertainOnly || issues.imageOnly) && (
            <ul className="pdf-recognition-issues">
              {([
                ['recognitionFailedPages', issues.failedPages],
                ['recognitionUnrecognizedPages', issues.unrecognizedPages],
                ['recognitionLowConfidencePages', issues.lowConfidencePages],
              ] as const).map(([key, pages]) => pages.length > 0 && (
                <li key={key}>{t(`library.status.${key}`)} <bdi>{pages.length.toLocaleString(i18n.language)}</bdi></li>
              ))}
            </ul>
          )}
          {canReview ? (
            <div className="pdf-recognition-actions">
              <button type="button" className={'pdf-recognition-action pdf-review-open' + (failuresOnly ? '' : ' pdf-recognition-action-primary')}
                onClick={onReview ?? (() => setReviewOpen(true))}>
                {issueCount === 1 ? t('reader.pdf.reviewSingle', { page: singlePage }) : t('reader.pdf.reviewPages')}
              </button>
              <button type="button" className={'pdf-recognition-action pdf-recognition-again' + (failuresOnly ? ' pdf-recognition-action-primary' : '')}
                disabled={busy} onClick={onRetry ?? (() => setRetryLanguage(status.recognitionLanguage ?? 'eng'))}>
                <RetryIcon />
                {t(onRetry ? 'reader.pdf.retryPages' : 'library.status.retryWithTesseract')}
              </button>
            </div>
          ) : <span>{t('reader.pdf.reviewUnavailable')}</span>}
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
