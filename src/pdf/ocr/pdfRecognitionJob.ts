import type { PdfOcrEngineId } from './pdfOcrEngine'
import type { PdfRecognitionIssues } from './recognizePdf'
import type { PdfOcrLanguage } from './tesseractOcr'
import {
  isUploadedPdfDocumentUrl,
  type UploadedDocument,
} from '../../uploads/DocumentUploads'

const STORAGE_KEY = 'papercut.pdfRecognitionJob.v1'
const SESSION_ID = globalThis.crypto?.randomUUID?.() ?? String(Date.now())
let pausedAttempt: string | undefined
const MAX_RECOVERY_PAGES = 2_000

export const PDF_OCR_INTERRUPTED = 'pdf-ocr-interrupted'

export interface PdfRecognitionJob {
  documentUrl: string
  language: PdfOcrLanguage
  improveIssues?: PdfRecognitionIssues
  engine?: PdfOcrEngineId
  attempt?: string
  generation?: number
  sessionId: string
}

export function matchesRecognitionDocument(job: PdfRecognitionJob, document: UploadedDocument) {
  // Legacy jobs predate staged attempts and generation numbers.
  const generationMatches = !job.attempt || job.generation === document.ocrGeneration
  return document.sourceKind === 'pdf' && document.url === job.documentUrl && generationMatches
}

/** Read the small recovery marker; recognized page payloads remain in native storage. */
export function getPdfRecognitionJob(): PdfRecognitionJob | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    return raw ? parsePdfRecognitionJob(JSON.parse(raw)) : null
  } catch {
    return null
  }
}

/** Release a failed attempt for immediate retry without deleting its staged pages. */
export function pausePdfRecognitionJob(attempt: string): boolean {
  const job = getPdfRecognitionJob()
  if (!job || job.attempt !== attempt) {
    return false
  }
  // The persisted marker already survives a restart.
  pausedAttempt = attempt
  return true
}

/** Return paused or previous-session work, never the current live job. */
export function getInterruptedPdfRecognitionJob(): PdfRecognitionJob | null {
  const job = getPdfRecognitionJob()
  const paused = pausedAttempt !== undefined && job?.attempt === pausedAttempt
  return paused || job?.sessionId !== SESSION_ID ? job : null
}

/** Persist enough intent to resume while each completed page is stored atomically. */
export function savePdfRecognitionJob(
  documentUrl: string,
  language: PdfOcrLanguage,
  attempt: string,
  improveIssues?: PdfRecognitionIssues,
  engine?: PdfOcrEngineId,
  generation?: number,
): void {
  try {
    pausedAttempt = undefined
    localStorage.setItem(STORAGE_KEY, JSON.stringify({
      documentUrl,
      language,
      improveIssues,
      engine,
      attempt,
      generation,
      sessionId: SESSION_ID,
    } satisfies PdfRecognitionJob))
  } catch {
    // Recovery metadata is best effort; unavailable browser storage must not stop OCR.
  }
}

export function newPdfRecognitionAttempt(): string {
  return globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`
}

/** Clear only the matching job so stale cleanup cannot remove newer work. */
export function clearPdfRecognitionJob(documentUrl: string): void {
  try {
    if (getPdfRecognitionJob()?.documentUrl === documentUrl) {
      pausedAttempt = undefined
      localStorage.removeItem(STORAGE_KEY)
    }
  } catch {
    // Best-effort cleanup mirrors the storage write behavior above.
  }
}

export function parsePdfRecognitionJob(value: unknown): PdfRecognitionJob | null {
  if (!value || typeof value !== 'object') {
    return null
  }
  const job = value as Partial<PdfRecognitionJob>
  const validDocument = typeof job.documentUrl === 'string' && isUploadedPdfDocumentUrl(job.documentUrl)
  const knownLanguage = job.language === 'eng' || job.language === 'ara'
  // Legacy recovery markers predate engine selection and staged pages.
  const knownEngine = job.engine === undefined || job.engine === 'tesseract' || job.engine === 'myna'
  const validAttempt = job.attempt === undefined ||
    (typeof job.attempt === 'string' && job.attempt.length > 0 && job.attempt.length <= 100)
  const validGeneration = job.generation === undefined || (Number.isSafeInteger(job.generation) && job.generation >= 1)
  const validSession = typeof job.sessionId === 'string' && validAttempt && validGeneration
  if (!validDocument || !knownLanguage || !knownEngine || !validSession || !isRecognitionIssues(job.improveIssues)) {
    return null
  }
  return job as PdfRecognitionJob
}

function isRecognitionIssues(value: unknown): value is PdfRecognitionIssues | undefined {
  if (value === undefined) {
    return true
  }
  if (!value || typeof value !== 'object') {
    return false
  }
  const issues = value as Partial<PdfRecognitionIssues>
  if (!isPageList(issues.failedPages) ||
      !isPageList(issues.unrecognizedPages) ||
      !isPageList(issues.lowConfidencePages)) {
    return false
  }
  return issues.failedPages.length + issues.unrecognizedPages.length +
    issues.lowConfidencePages.length <= MAX_RECOVERY_PAGES
}

function isPageList(value: unknown): value is number[] {
  return Array.isArray(value) && value.length <= MAX_RECOVERY_PAGES && value.every((page) => (
    Number.isInteger(page) && page > 0 && page <= MAX_RECOVERY_PAGES
  ))
}
