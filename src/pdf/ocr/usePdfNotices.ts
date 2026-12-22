import { pdfReviewPageCount } from './pdfRecognitionPromptState'
import {
  useEffect,
  useRef,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { DocumentImportStatus } from '../../hooks/libraryOperationStatus'
import { useActionNotice } from '../../hooks/useActionNotice'

/**
 * A saved review can outlive the reader session. Announce only the transition
 * from a live job, and let the export dialog own feedback while it is open.
 */
export function usePdfNotices(documentImport: DocumentImportStatus, selectedDoc: string | null, exportUrl?: string) {
  const { t } = useTranslation()
  const pdfNotice = useActionNotice()
  const previousJob = useRef(documentImport)
  const { showNotice: showPdfNotice } = pdfNotice
  useEffect(() => {
    const previous = previousJob.current
    previousJob.current = documentImport
    const justFinished = previous.status === 'recognizing' && documentImport.status === 'recognized'
    const readingThisPdf = selectedDoc && documentImport.documentUrl === selectedDoc
    if (!justFinished || !readingThisPdf || exportUrl === selectedDoc) {
      return
    }
    const issues = documentImport.recognitionIssues
    const count = pdfReviewPageCount(issues)
    const failed = Boolean(issues?.failedPages.length)
    let message = t('reader.pdf.recognitionComplete')
    if (issues?.imageOnly) {
      message = t('reader.pdf.imageOnlyExport')
    } else if (documentImport.retrySummary) {
      message = t('reader.pdf.retrySummary', documentImport.retrySummary)
    } else if (count) {
      message = t(failed ? 'reader.pdf.incomplete' : 'reader.pdf.finished')
    }
    if (count) {
      message += ' ' + t('library.status.recognitionPagesToReview', { count })
    }
    showPdfNotice({
      status: failed ? 'error' : 'success',
      message,
    })
  }, [documentImport, selectedDoc, exportUrl, showPdfNotice, t])
  return pdfNotice
}
