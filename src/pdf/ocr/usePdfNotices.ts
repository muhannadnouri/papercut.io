import {
  useEffect,
  useRef,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { DocumentImportStatus } from '../../hooks/useUploadedLibrary'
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
    if (previous.status !== 'recognizing' || documentImport.status !== 'recognized' ||
        !selectedDoc || documentImport.documentUrl !== selectedDoc || exportUrl === selectedDoc) {
      return
    }
    const issues = documentImport.recognitionIssues
    const count = (issues?.failedPages.length ?? 0) + (issues?.unrecognizedPages.length ?? 0) +
      (issues?.lowConfidencePages.length ?? 0)
    showPdfNotice({
      status: issues?.failedPages.length ? 'error' : 'success',
      message: documentImport.retrySummary
        ? [t('reader.pdf.retrySummary', documentImport.retrySummary),
          count ? t('library.status.recognitionPagesToReview', { count }) : ''].join(' ').trim()
        : count
          ? [t(issues?.failedPages.length ? 'reader.pdf.incomplete' : 'reader.pdf.finished'),
            t('library.status.recognitionPagesToReview', { count })].join(' ')
          : t('reader.pdf.recognitionComplete'),
    })
  }, [documentImport, selectedDoc, exportUrl, showPdfNotice, t])
  return pdfNotice
}
