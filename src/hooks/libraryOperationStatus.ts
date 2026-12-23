import type { PdfOcrEngineId } from '../pdf/ocr/pdfOcrEngine'
import type { PdfOcrLanguage } from '../pdf/ocr/tesseractOcr'
import type {
  PdfRecognitionProgress,
  PdfRecognitionResult,
  PdfRecognitionIssues,
} from '../pdf/ocr/recognizePdf'
import type {
  UploadedDocument,
  UploadedDocumentBatchProgress,
  UploadedDocumentBatchResult,
  UploadedDocumentDeleteBatchProgress,
  UploadedDocumentDeleteBatchResult,
} from '../uploads/DocumentUploads'
import { PDF_OCR_INTERRUPTED } from '../pdf/ocr/pdfRecognitionJob'
import { pdfReviewPageCount } from '../pdf/ocr/pdfRecognitionPromptState'

const DOCUMENT_BATCH_IMPORT_FORMATS = ['batch', 'drop', 'open', 'folder', 'scan', 'photos'] as const
export type DocumentBatchImportFormat = typeof DOCUMENT_BATCH_IMPORT_FORMATS[number]

// Keep operation state locale-neutral so the owning UI can translate it and
// isolate user titles without parsing preformatted English messages.
export type DocumentImportStatus = {
  status: 'idle' | 'importing' | 'imported' | 'recognizing' | 'recognized' | 'deleting' | 'deleted' | 'cancelled' | 'error'
  format?: DocumentBatchImportFormat | 'paste' | 'pdf-ocr' | 'delete-batch'
  title?: string
  bytesFreed?: number
  message?: string
  batchProgress?: UploadedDocumentBatchProgress
  batchResult?: UploadedDocumentBatchResult
  deleteProgress?: UploadedDocumentDeleteBatchProgress
  deleteResult?: UploadedDocumentDeleteBatchResult
  recognitionProgress?: PdfRecognitionProgress
  retrySummary?: PdfRecognitionResult['retrySummary']
  recognitionIssues?: PdfRecognitionIssues
  recognitionLanguage?: PdfOcrLanguage
  recognitionEngine?: PdfOcrEngineId
  documentUrl?: string
  cancelRequested?: boolean
  cancelError?: string
  libraryRefreshFailed?: boolean
  refreshing?: boolean
  finishingSaved?: boolean
  deletingFolder?: boolean
  discardFailed?: boolean
  resumeFailed?: boolean
  recognitionDeferred?: boolean
}

export function isDocumentBatchImportFormat(format: DocumentImportStatus['format']): format is DocumentBatchImportFormat {
  return DOCUMENT_BATCH_IMPORT_FORMATS.some(candidate => candidate === format)
}

export function hasImageWarnings(document: UploadedDocument) {
  return Object.values(document.importImageWarnings ?? {}).some(count => count > 0)
}

export function hasFormattingWarnings(document: UploadedDocument) {
  return (document.sourceFormatting?.warnings.length ?? 0) > 0
}

export type LibraryNoticeTone = Exclude<DocumentImportStatus['status'], 'cancelled'> | 'info' | 'warning'

/** Tone also controls dismissal. Surface partial failures before cancellation
 * or duplicates so the list of files needing attention stays available. */
export function libraryNoticeTone(status: DocumentImportStatus): LibraryNoticeTone {
  const { batchResult: batch, deleteResult: deletion } = status
  const needsRecovery = status.message === PDF_OCR_INTERRUPTED || status.recognitionDeferred
  const needsReview = status.status === 'recognized' && pdfReviewPageCount(status.recognitionIssues) > 0
  const partialImport = Boolean(batch?.failures.length && batch.imported.length)
  const partialDeletion = Boolean(deletion?.failures.length && deletion.deleted.length)
  const hasWarnings = batch?.imported.some(doc => hasFormattingWarnings(doc) || hasImageWarnings(doc))

  if (needsRecovery || needsReview || hasWarnings || partialImport || partialDeletion) {
    return 'warning'
  }
  if (status.status === 'error' || batch?.failures.length || deletion?.failures.length) {
    return 'error'
  }
  if (status.libraryRefreshFailed) {
    return status.status === 'idle' ? 'error' : 'warning'
  }
  if (status.status === 'cancelled' || batch?.alreadyInLibrary?.length) {
    return 'info'
  }
  return status.status
}

export function isAutoDismissibleTone(tone: LibraryNoticeTone) {
  return tone === 'imported' || tone === 'deleted' || tone === 'recognized' || tone === 'info'
}
