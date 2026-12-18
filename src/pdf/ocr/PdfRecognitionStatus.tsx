import type { PdfOcrEngineId } from './pdfOcrEngine'
import {
  RetryIcon,
  StopIcon,
} from '../../components/icons'
import { Trans } from 'react-i18next'
import type { TFunction } from 'i18next'
import type { ReactNode } from 'react'
import type { DocumentImportStatus } from '../../hooks/useUploadedLibrary'
import { PDF_OCR_NO_TEXT } from './recognizePdf'
import type { PdfOcrLanguage } from './tesseractOcr'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'
import { pdfRecognitionIssueAction } from './pdfRecognitionPromptState'
import './PdfRecognitionStatus.css'

/** Present the shared OCR progress, cancellation, review, and acceptance lifecycle. */
export function PdfRecognitionStatus({
  status,
  t,
  onCancel,
  onRecognize,
  onAccept,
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
  onAccept: (documentUrl: string) => void | Promise<boolean>
  showDocumentTitle?: boolean
}) {
  const progress = status.recognitionProgress
  const recognizing = status.status === 'recognizing'
  const title = status.title ?? ''
  const issues = status.recognitionIssues
  const retryDocumentUrl = status.documentUrl
  const issueCount = (issues?.failedPages.length ?? 0) +
    (issues?.unrecognizedPages.length ?? 0) +
    (issues?.lowConfidencePages.length ?? 0)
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
    message = showDocumentTitle && <bdi className="pdf-recognition-outcome-title" title={title}>{title}</bdi>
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
      {(message || recognizing) && <div className="pdf-recognition-status-row">
        <span className="pdf-recognition-message" role="status" aria-atomic="true">
          {recognizing && percent === null && <span className="spinner" aria-hidden="true" />}
          {message}
        </span>
        {recognizing && (
          <button
            type="button"
            className="job-cancel-button"
            disabled={status.cancelRequested}
            onClick={() => void onCancel()}
          >
            <StopIcon />
            {status.cancelRequested ? t('library.status.stopping') : t('common.cancel')}
          </button>
        )}
      </div>}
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
          <details className={`pdf-recognition-issues pdf-recognition-issues-${issueAction}`}>
            <summary>{t('library.status.recognitionPagesToReview', { count: issueCount })}</summary>
            <ul>
              {issues.failedPages.length > 0 && (
                <li>{t('library.status.recognitionFailedPages', { pages: issues.failedPages.join(', ') })}</li>
              )}
              {issues.unrecognizedPages.length > 0 && (
                <li>{t('library.status.recognitionUnrecognizedPages', { pages: issues.unrecognizedPages.join(', ') })}</li>
              )}
              {issues.lowConfidencePages.length > 0 && (
                <li>{t('library.status.recognitionLowConfidencePages', { pages: issues.lowConfidencePages.join(', ') })}</li>
              )}
            </ul>
          </details>
          {issueAction === 'accept' && !status.recognitionImprovementAttempted && status.recognitionEngine !== 'myna' && (
            <p className="pdf-recognition-review-help">
              {t('library.status.recognitionRetryHelp')}
            </p>
          )}
          {retryDocumentUrl && (
            <div className="pdf-recognition-actions">
              {issueAction === 'retry' && (
                <button
                  type="button"
                  className="pdf-recognition-action"
                  onClick={() => void onRecognize(retryDocumentUrl, status.recognitionLanguage ?? 'eng', undefined, status.recognitionEngine)}
                >
                  <RetryIcon />
                  {t('library.status.retryRecognitionPages')}
                </button>
              )}
              {status.status === 'recognized' && issueAction === 'accept' && (
                <>
                  <button
                    type="button"
                    className="pdf-recognition-action pdf-recognition-action-primary"
                    onClick={() => void onAccept(retryDocumentUrl)}
                  >
                    <CheckIcon />
                    {t('library.status.useRecognizedText')}
                  </button>
                  {!status.recognitionImprovementAttempted && status.recognitionEngine !== 'myna' && (
                    <button
                      type="button"
                      className="pdf-recognition-action"
                      onClick={() => void onRecognize(
                        retryDocumentUrl,
                        status.recognitionLanguage ?? 'eng',
                        issues,
                        status.recognitionEngine,
                      )}
                    >
                      <RetryIcon />
                      {t('library.status.improveRecognitionPages')}
                    </button>
                  )}
                </>
              )}
              {status.recognitionEngine === 'myna' && (
                <button type="button"
                  className="pdf-recognition-action"
                  onClick={() => void onRecognize(retryDocumentUrl, status.recognitionLanguage ?? 'eng', issues, 'tesseract')}
                >
                  <RetryIcon />
                  {t('library.status.retryWithTesseract')}
                </button>
              )}
            </div>
          )}
          {showDocumentTitle && issueAction === 'accept' && (
            <p className="pdf-recognition-accept-help">
              {t('library.status.recognitionAcceptHelp')}
            </p>
          )}
        </div>
      )}
    </div>
  )
}

function CheckIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="m5 12 4 4L19 6" />
    </svg>
  )
}
