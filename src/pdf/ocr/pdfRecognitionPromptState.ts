import type { DocumentImportStatus } from '../../hooks/libraryOperationStatus'
import type { UploadedDocumentTextStatus } from '../../uploads/DocumentUploads'
import type { PdfRecognitionIssues } from './recognizePdf'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'

export type PdfRecognitionIndicatorState = 'running' | 'attention' | 'error' | 'none'

/** Keep OCR feedback attached to the PDF that started the shared job. */
export function isPdfRecognitionStatusForDocument(
  status: DocumentImportStatus,
  documentUrl: string,
): boolean {
  return status.format === 'pdf-ocr' && status.documentUrl === documentUrl
}

/** Map the shared OCR lifecycle to one unambiguous reader-toolbar indicator. */
export function pdfRecognitionIndicatorState(
  status: DocumentImportStatus,
  documentUrl: string,
  textStatus?: UploadedDocumentTextStatus,
): PdfRecognitionIndicatorState {
  if (isPdfRecognitionStatusForDocument(status, documentUrl)) {
    if (status.status === 'recognizing') {
      return 'running'
    }
    if (status.status === 'error') {
      return status.message === PDF_OCR_INTERRUPTED ? 'attention' : 'error'
    }
    if (status.status === 'recognized') {
      return pdfRecognitionIssueAction(status.recognitionIssues) ? 'attention' : 'none'
    }
  }

  return textStatus === 'recognition-required' ? 'attention' : 'none'
}

/** The native finalizer enforces one review reason per page. */
export function pdfReviewPageCount(issues?: PdfRecognitionIssues) {
  return issues ? issues.failedPages.length + issues.unrecognizedPages.length + issues.lowConfidencePages.length : 0
}

/** Retry technical failures, but keep uncertain pages available for review. */
export function pdfRecognitionIssueAction(
  issues?: PdfRecognitionIssues,
): 'retry' | 'review' | null {
  if ((issues?.failedPages.length ?? 0) > 0) {
    return 'retry'
  }
  if ((issues?.unrecognizedPages.length ?? 0) > 0 ||
      (issues?.lowConfidencePages.length ?? 0) > 0) {
    return 'review'
  }
  return null
}
