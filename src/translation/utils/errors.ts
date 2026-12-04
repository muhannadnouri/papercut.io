import i18n from '../../i18n'
import { TranslationError } from '../api/nativeTranslation'

const ERROR_KEYS = {
  'translation-unavailable': 'translation.errors.unavailable',
  'model-not-installed': 'translation.errors.modelNotInstalled',
  'unsupported-translation-option': 'translation.errors.unsupportedOption',
  'operation-in-progress': 'translation.errors.operationInProgress',
  'operation-cancelled': 'translation.errors.operationCancelled',
  'source-not-found': 'translation.errors.sourceNotFound',
  'lower-coverage': 'translation.errors.lowerCoverage',
  'no-accepted-passages': 'translation.errors.noAcceptedPassages',
  'no-translatable-text': 'translation.errors.noTranslatableText',
  'quality-check-failed': 'translation.errors.qualityCheckFailed',
  'translated-document-not-found': 'translation.errors.documentNotFound',
} as const

// Localize recognized native error codes and retain the diagnostic for unknown errors.
export function translationErrorMessage(error: unknown): string {
  if (error instanceof TranslationError) {
    const key = ERROR_KEYS[error.code as keyof typeof ERROR_KEYS]
    if (key) return i18n.t(key)
  }
  return translationErrorDetail(error)
}

// Preserve a readable diagnostic from both Error instances and plain IPC rejections.
export function translationErrorDetail(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

// Describe a Library refresh failure separately from the translation operation that triggered it.
export function translationLibraryRefreshError(error: unknown): string {
  return i18n.t('translation.errors.libraryRefresh', {
    detail: translationErrorDetail(error),
  })
}
