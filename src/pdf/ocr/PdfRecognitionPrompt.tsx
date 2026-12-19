import type { PdfOcrEngineId } from './pdfOcrEngine'
import {
  useId,
  useState,
} from 'react'
import {
  Button,
  Dialog,
  DialogTrigger,
  Popover,
} from 'react-aria-components'
import { useTranslation } from 'react-i18next'
import { AppSelect } from '../../components/AppSelect/AppSelect'
import { PdfReadingCopyExport } from '../../document-export/PdfReadingCopyExport'
import { usePdfReadingCopyAvailability } from '../../document-export/usePdfReadingCopyAvailability'
import type { ActionNoticeState } from '../../hooks/useActionNotice'
import type { DocumentImportStatus } from '../../hooks/useUploadedLibrary'
import type { UploadedDocumentTextStatus } from '../../uploads/DocumentUploads'
import { PdfRecognitionStatus } from './PdfRecognitionStatus'
import {
  isPdfRecognitionStatusForDocument,
  pdfRecognitionIndicatorState,
  pdfRecognitionIssueAction,
} from './pdfRecognitionPromptState'
import type { PdfOcrLanguage } from './tesseractOcr'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'
import { PDF_OCR_NO_TEXT } from './recognizePdf'
import './PdfRecognitionPrompt.css'

/** Offer OCR where its benefit is visible, while reusing the shared job state. */
export function PdfRecognitionPrompt({
  documentUrl,
  pageCount,
  textStatus,
  status,
  onCancel,
  onRecognize,
  onAccept,
  onExportNotice,
  mynaInstalled,
  onManageOcr,
}: {
  documentUrl: string
  pageCount?: number
  textStatus?: UploadedDocumentTextStatus
  status: DocumentImportStatus
  onCancel: () => void | Promise<void>
  onRecognize: (
    documentUrl: string,
    language: PdfOcrLanguage,
    improveIssues?: DocumentImportStatus['recognitionIssues'],
    engine?: PdfOcrEngineId,
  ) => void | Promise<boolean>
  onAccept: (documentUrl: string) => void | Promise<boolean>
  onExportNotice: (notice: ActionNoticeState) => void
  mynaInstalled?: boolean
  onManageOcr?: () => void
}) {
  const { t } = useTranslation()
  const titleId = useId()
  const languageLabelId = useId()
  const engineLabelId = useId()
  const [open, setOpen] = useState(false)
  const [engine, setEngine] = useState<PdfOcrEngineId>('tesseract')
  const [language, setLanguage] = useState<PdfOcrLanguage>()
  const recognitionRequired = textStatus === 'recognition-required'
  const recognitionAvailable = textStatus === 'recognition-available'
  const ownsStatus = isPdfRecognitionStatusForDocument(status, documentUrl)
  const recognizing = ownsStatus && status.status === 'recognizing'
  const issueAction = ownsStatus && status.status === 'recognized'
    ? pdfRecognitionIssueAction(status.recognitionIssues)
    : null
  const operationBusy = status.status === 'importing' || status.status === 'recognizing' ||
    status.status === 'deleting'
  const noText = ownsStatus && status.message === PDF_OCR_NO_TEXT
  const savedLanguage = ownsStatus ? status.recognitionLanguage : undefined
  const activeLanguage = (noText ? language ?? savedLanguage : savedLanguage ?? language) ?? 'eng'
  const indicator = pdfRecognitionIndicatorState(status, documentUrl, textStatus)
  const interrupted = ownsStatus && status.message === PDF_OCR_INTERRUPTED

  const ready = textStatus === 'ready'
  const activeEngine = interrupted && status.recognitionEngine
    ? status.recognitionEngine
    : mynaInstalled ? engine : 'tesseract'
  const readingCopy = usePdfReadingCopyAvailability(documentUrl, textStatus, operationBusy)
  const showForm = (recognitionRequired || recognitionAvailable || (ready && (mynaInstalled || readingCopy)) || interrupted) &&
    !recognizing && !issueAction

  if (!recognitionRequired && !recognitionAvailable && !ownsStatus && !readingCopy && !showForm) {
    return null
  }

  const issues = ownsStatus ? status.recognitionIssues : undefined
  const issueCount = (issues?.failedPages.length ?? 0) +
    (issues?.unrecognizedPages.length ?? 0) +
    (issues?.lowConfidencePages.length ?? 0)
  const label = indicator === 'running'
    ? t('library.status.recognitionProgressLabel')
    : indicator === 'error'
      ? `${t('reader.pdf.textRecognition')}: ${noText ? t('library.status.recognitionNoText') : status.message}`
      : indicator === 'attention'
        ? issueCount > 0
          ? `${t('reader.pdf.textRecognition')}: ${t('library.status.recognitionPagesToReview', { count: issueCount })}`
          : `${t('reader.pdf.textRecognition')}: ${t(interrupted
            ? 'library.status.resumeRecognition'
            : 'reader.pdf.makeSearchable')}`
        : t('reader.pdf.textRecognition')
  return (
    <span className="pdf-recognition-control" title={label}>
      <DialogTrigger isOpen={open} onOpenChange={setOpen}>
        <Button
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
          placement="bottom end"
          offset={6}
          containerPadding={8}
          shouldFlip
        >
          <Dialog className="pdf-recognition-prompt" aria-labelledby={titleId}>
            <div className="pdf-recognition-prompt-copy">
              <h2 id={titleId}>{t('reader.pdf.textRecognition')}</h2>
              {!ownsStatus && showForm && (!ready || activeEngine === 'myna') && (
                <p>{t(activeEngine === 'myna'
                  ? 'reader.pdf.mynaRecognitionDescription'
                  : recognitionAvailable
                    ? 'reader.pdf.improveSearchableDescription'
                    : 'reader.pdf.makeSearchableDescription')}</p>
              )}
            </div>
            {ownsStatus && status.status !== 'idle' && (
              <PdfRecognitionStatus
                status={status}
                t={t}
                onCancel={onCancel}
                onRecognize={onRecognize}
                onAccept={onAccept}
              />
            )}
            {readingCopy && <PdfReadingCopyExport documentUrl={documentUrl} pageCount={pageCount} onNotice={notice => {
              if (notice.status === 'success') {
                setOpen(false)
              }
              onExportNotice(notice)
            }} />}
            {onManageOcr && !operationBusy && <div className="pdf-recognition-actions">
              <button type="button" className="pdf-recognition-action" onClick={onManageOcr}>
                {t('reader.pdf.manageOcrModels')}
              </button>
            </div>}
            {showForm && (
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
                  <span id={languageLabelId}>{t('library.scanSetup.textLanguage')}</span>
                  <AppSelect
                    value={activeLanguage}
                    ariaLabelledBy={languageLabelId}
                    disabled={ownsStatus && !noText}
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
                    onChange={(value) => setLanguage(value as PdfOcrLanguage)}
                  />
                </div>}
                <div className="pdf-recognition-actions">
                  <button
                    type="button"
                    className="pdf-recognition-action pdf-recognition-action-primary pdf-recognition-prompt-primary"
                    disabled={operationBusy || (activeEngine === 'myna' && !mynaInstalled)}
                    onClick={() => void onRecognize(documentUrl, activeLanguage, undefined, activeEngine)}
                  >
                    <TextRecognitionIcon />
                    <span>{t(interrupted
                      ? 'library.status.resumeRecognition'
                      : activeEngine === 'myna'
                        ? 'reader.pdf.recognizeWithMyna'
                        : ready
                          ? 'reader.pdf.recognizeWithTesseract'
                          : recognitionAvailable
                            ? 'reader.pdf.improveSearchable'
                            : 'reader.pdf.makeSearchable')}</span>
                  </button>
                </div>
              </div>
            )}
          </Dialog>
        </Popover>
      </DialogTrigger>
    </span>
  )
}

function TextRecognitionIcon() {
  return (
    <svg className="pdf-recognition-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M8 3H5a2 2 0 0 0-2 2v3m13-5h3a2 2 0 0 1 2 2v3M8 21H5a2 2 0 0 1-2-2v-3m13 5h3a2 2 0 0 0 2-2v-3M7 12h10M9 9h6m-5 6h4" />
    </svg>
  )
}
