import type { PdfOcrEngineId } from './pdfOcrEngine'
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import {
  Button,
  Dialog,
  DialogTrigger,
  Popover,
} from 'react-aria-components'
import { useTranslation } from 'react-i18next'
import { createPortal } from 'react-dom'
import {
  AppDialog,
  AppDialogBackButton,
} from '../../components/AppDialog/AppDialog'
import { AppSelect } from '../../components/AppSelect/AppSelect'
import { PdfReadingCopyExport } from '../../document-export/PdfReadingCopyExport'
import { PdfRecognitionReview } from './PdfRecognitionReview'
import type { ActionNoticeState } from '../../hooks/useActionNotice'
import type { DocumentImportStatus } from '../../hooks/libraryOperationStatus'
import {
  uploadedPdfHasOcrText,
  type PdfReview,
  type UploadedDocumentTextStatus,
} from '../../uploads/DocumentUploads'
import {
  PdfRecognitionStatus,
  type PdfRecognitionHandler,
  RecognitionLanguage,
} from './PdfRecognitionStatus'
import {
  isPdfRecognitionStatusForDocument,
  pdfRecognitionIndicatorState,
  pdfRecognitionIssueAction,
  pdfReviewPageCount,
} from './pdfRecognitionPromptState'
import type { PdfOcrLanguage } from './tesseractOcr'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'
import { PDF_OCR_NO_TEXT } from './recognizePdf'
import './PdfRecognitionPrompt.css'

/** Offer OCR where its benefit is visible, while reusing the shared job state. */
export function PdfRecognitionPrompt({
  documentUrl,
  pageCount,
  legacyImport,
  textStatus,
  status: job,
  exportOpen,
  onCloseExport,
  review,
  onCancel,
  onRecognize,
  onDone,
  onExportNotice,
  mynaInstalled,
  onManageOcr,
}: {
  documentUrl: string
  pageCount?: number
  legacyImport?: boolean
  textStatus?: UploadedDocumentTextStatus
  status: DocumentImportStatus
  onCancel: () => void | Promise<void>
  onRecognize: PdfRecognitionHandler
  review?: PdfReview
  exportOpen?: boolean
  onCloseExport: () => void
  onDone: () => void
  onExportNotice: (notice: ActionNoticeState) => void
  mynaInstalled?: boolean
  onManageOcr?: () => void
}) {
  const { t } = useTranslation()
  const titleId = useId()
  const engineLabelId = useId()
  const [open, setOpen] = useState(false)
  const [reviewOpen, setReviewOpen] = useState(false)
  const [view, setView] = useState<'overview' | 'retry' | 'all'>('overview')
  const trigger = useRef<HTMLButtonElement>(null)
  const live = isPdfRecognitionStatusForDocument(job, documentUrl)
  const status: DocumentImportStatus = !live && review ? {
    status: 'recognized',
    format: 'pdf-ocr',
    documentUrl,
    recognitionIssues: review,
    recognitionLanguage: review.language,
    recognitionEngine: review.engine,
  } : job
  const panelRef = useRef<HTMLDivElement>(null)
  const nextFocus = useRef<string>(null)
  useLayoutEffect(() => {
    if (nextFocus.current) {
      panelRef.current?.querySelector<HTMLElement>(nextFocus.current)?.focus()
      nextFocus.current = null
    }
  }, [view])
  const [engine, setEngine] = useState<PdfOcrEngineId>('tesseract')
  const [language, setLanguage] = useState<PdfOcrLanguage>()
  const recognitionRequired = textStatus === 'recognition-required'
  const recognitionAvailable = textStatus === 'recognition-available'
  const ownsStatus = isPdfRecognitionStatusForDocument(status, documentUrl)
  const recognizing = ownsStatus && status.status === 'recognizing'
  const issueAction = ownsStatus && status.status === 'recognized'
    ? pdfRecognitionIssueAction(status.recognitionIssues)
    : null
  const operationBusy = job.status === 'importing' || job.status === 'recognizing' || job.status === 'deleting'
  const noText = ownsStatus && status.message === PDF_OCR_NO_TEXT
  const savedLanguage = ownsStatus ? status.recognitionLanguage : undefined
  const activeLanguage = (status.message === PDF_OCR_INTERRUPTED ? savedLanguage : language ?? savedLanguage) ?? 'eng'
  const indicator = pdfRecognitionIndicatorState(status, documentUrl, textStatus)
  const interrupted = ownsStatus && status.message === PDF_OCR_INTERRUPTED

  const ready = textStatus === 'ready'
  const activeEngine = interrupted && status.recognitionEngine
    ? status.recognitionEngine
    : mynaInstalled ? engine : 'tesseract'
  const overview = view === 'overview'
  const retry = view === 'retry' && Boolean(issueAction)
  const [hasOcr, setHasOcr] = useState(false)
  useEffect(() => {
    if (!ready || review) {
      return
    }
    let current = true
    void uploadedPdfHasOcrText(documentUrl).then(value => {
      if (current) {
        setHasOcr(value)
      }
    }).catch(() => {})
    return () => {
      current = false
    }
  }, [documentUrl, ready, review])
  const completed = hasOcr || (ownsStatus && status.status === 'recognized')
  const needsRecovery = interrupted || noText || (ownsStatus && status.status === 'error')
  const showForm = !recognizing && (!overview || !completed || needsRecovery)
  const issues = ownsStatus ? status.recognitionIssues : undefined
  const issueCount = pdfReviewPageCount(issues)
  function toolbarLabel() {
    const title = t('reader.pdf.textRecognition')
    switch (indicator) {
      case 'running':
        return t('library.status.recognitionProgressLabel')
      case 'error':
        return `${title}: ${noText ? t('library.status.recognitionNoText') : status.message}`
      case 'attention': {
        const action = interrupted ? 'library.status.resumeRecognition' : 'reader.pdf.makeSearchable'
        const detail = issueCount ? t('library.status.recognitionPagesToReview', { count: issueCount }) : t(action)
        return `${title}: ${detail}`
      }
      default:
        return title
    }
  }
  const label = toolbarLabel()

  function recognitionAction() {
    if (interrupted) {
      return t('library.status.resumeRecognition')
    }
    if (retry) {
      return t('reader.pdf.retryAction')
    }
    if (exportOpen || !overview || ready || activeEngine === 'myna') {
      return t('reader.pdf.recognizeText')
    }
    return t(recognitionAvailable ? 'reader.pdf.improveSearchable' : 'reader.pdf.makeSearchable')
  }

  function openView(next: 'overview' | 'retry' | 'all') {
    const returnFocus = retry ? '.pdf-recognition-again' : '.pdf-recognition-all'
    nextFocus.current = next === 'overview' ? returnFocus : 'h2'
    setView(next)
  }

  const recognitionForm = !live && job.message === PDF_OCR_INTERRUPTED
    ? <p>{t('library.status.recognitionDeferred')}</p> : (
      <div className="pdf-recognition-prompt-form">
        {mynaInstalled && <div className="pdf-recognition-prompt-language">
          <span id={engineLabelId}>{t('reader.pdf.recognitionEngine')}</span>
          <AppSelect value={activeEngine} ariaLabelledBy={engineLabelId} disabled={interrupted || operationBusy}
            options={[{
              value: 'tesseract',
              label: 'Tesseract',
            }, {
              value: 'myna',
              label: 'Myna',
            }]}
            onChange={(value) => setEngine(value as PdfOcrEngineId)} />
        </div>}
        {activeEngine === 'tesseract' && <div className="pdf-recognition-prompt-language">
          <RecognitionLanguage value={activeLanguage} disabled={interrupted || operationBusy} onChange={setLanguage} />
        </div>}
        <div className="pdf-recognition-actions">
          <button
            type="button"
            className="pdf-recognition-action pdf-recognition-prompt-primary pdf-recognition-action-primary"
            disabled={operationBusy || (activeEngine === 'myna' && !mynaInstalled)}
            onClick={() => {
              if (!overview) {
                nextFocus.current = 'h2'
                setView('overview')
              }
              if (interrupted) {
                void onRecognize(documentUrl, activeLanguage, undefined, activeEngine, 'resume')
              } else {
                void onRecognize(documentUrl, activeLanguage, retry ? issues : undefined, activeEngine)
              }
            }}
          >
            <TextRecognitionIcon />
            <span>{recognitionAction()}</span>
          </button>
        </div>
      </div>
    )

  const result = ownsStatus && status.status !== 'idle' && (
    <PdfRecognitionStatus status={status} t={t} onCancel={onCancel} onRecognize={onRecognize}
      busy={operationBusy}
      onReview={() => {
        setReviewOpen(true)
        setOpen(false)
      }}
      onRetry={() => openView('retry')} />
  )
  const canExport = ready || recognitionAvailable || (recognitionRequired && review?.imageOnly)
  const canRerun = ready && (legacyImport || hasOcr || mynaInstalled)
  const showTrigger = recognitionRequired || recognitionAvailable || ownsStatus || canRerun
  const portal = typeof document === 'undefined' ? undefined : document.fullscreenElement ?? document.body
  const exportDialog = exportOpen && (canExport && !operationBusy
    ? <PdfReadingCopyExport documentUrl={documentUrl} pageCount={pageCount}
      imageOnly={review?.imageOnly}
      partial={recognitionAvailable || Boolean(review || issueAction)}
      onCancel={onCloseExport} onNotice={notice => {
        if (notice.status === 'success') {
          onCloseExport()
        }
        onExportNotice(notice)
      }} />
    : <AppDialog title={t('reader.pdf.readingCopyExportOptions')} onCancel={onCloseExport} showCloseButton>
      {recognizing || (ownsStatus && status.status !== 'recognized') ? result : null}
      {!recognizing && <p>{t(operationBusy ? 'reader.pdf.exportBusy' : 'reader.pdf.exportNeedsText')}</p>}
      {!operationBusy && recognitionRequired && recognitionForm}
    </AppDialog>)

  return (
    <>
      {exportDialog && portal && createPortal(exportDialog, portal)}
      {reviewOpen && issueAction && issues && portal && createPortal(<PdfRecognitionReview documentUrl={documentUrl} issues={issues}
        onClose={() => {
          setReviewOpen(false)
          trigger.current?.focus()
        }} />, portal)}
      {showTrigger && <span className="pdf-recognition-control" title={label}>
        <DialogTrigger isOpen={open} onOpenChange={next => {
          setOpen(next)
          if (!next) {
            setView('overview')
          }
        }}>
          <Button
            ref={trigger}
            className="pdf-recognition-trigger"
            aria-label={label}
            aria-busy={recognizing || undefined}
          >
            <TextRecognitionIcon />
            {indicator === 'running' && (
              <span className="spinner pdf-recognition-activity" aria-hidden="true" />
            )}
            {indicator === 'attention' && (
              <span className="pdf-recognition-attention" aria-hidden="true" />
            )}
            {indicator === 'error' && (
              <span className="pdf-recognition-attention pdf-recognition-error" aria-hidden="true" />
            )}
          </Button>
          <Popover
            className="pdf-recognition-popover"
            UNSTABLE_portalContainer={portal && portal instanceof HTMLElement ? portal : undefined}
            placement="bottom end"
            offset={6}
            containerPadding={8}
            shouldFlip
          >
            <Dialog ref={panelRef} className="pdf-recognition-prompt" aria-labelledby={titleId}>
              <div className="pdf-recognition-prompt-copy">
                <div className="pdf-recognition-prompt-heading">
                  {!overview && <div className="app-dialog-navigation">
                    <AppDialogBackButton onBack={() => openView('overview')} />
                  </div>}
                  <h2 id={titleId} tabIndex={-1}>{t(overview
                    ? 'reader.pdf.textRecognition' : retry ? 'reader.pdf.retryAction' : 'reader.pdf.recognizeAgain')}</h2>
                </div>
                {retry && <p>{t('reader.pdf.retryScope', { count: issueCount })}</p>}
                {overview && showForm && !ownsStatus && (!ready || activeEngine === 'myna') && (
                  <p>{t(activeEngine === 'myna'
                    ? 'reader.pdf.mynaRecognitionDescription'
                    : recognitionAvailable
                      ? 'reader.pdf.improveSearchableDescription'
                      : 'reader.pdf.makeSearchableDescription')}</p>
                )}
              </div>
              {overview && result}
              {overview && completed && !showForm && (
                <div className="pdf-recognition-actions pdf-recognition-footer">
                  <button type="button" className="pdf-recognition-action pdf-recognition-again pdf-recognition-all" disabled={operationBusy}
                    onClick={() => openView('all')}>{t('reader.pdf.recognizeAgainAction')}</button>
                  {issueAction && <button type="button" className="pdf-recognition-action" onClick={() => {
                    if (live) {
                      onDone()
                    }
                    setOpen(false)
                    trigger.current?.focus()
                  }}>{t('common.done')}</button>}
                </div>
              )}
              {overview && onManageOcr && !operationBusy && <div className="pdf-recognition-actions">
                <button type="button" className="pdf-recognition-action" onClick={onManageOcr}>
                  {t('reader.pdf.manageOcrModels')}
                </button>
              </div>}
              {showForm && recognitionForm}
            </Dialog>
          </Popover>
        </DialogTrigger>
      </span>}
    </>
  )
}

function TextRecognitionIcon() {
  return (
    <svg className="pdf-recognition-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M8 3H5a2 2 0 0 0-2 2v3m13-5h3a2 2 0 0 1 2 2v3M8 21H5a2 2 0 0 1-2-2v-3m13 5h3a2 2 0 0 0 2-2v-3M7 12h10M9 9h6m-5 6h4" />
    </svg>
  )
}
