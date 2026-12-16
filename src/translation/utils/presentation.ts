import type { TFunction } from 'i18next'

export function supportsTranslation(format?: string): boolean {
  return format === 'html' || format === 'epub' || format === 'txt' || format === 'markdown'
}

// Language names beat raw ISO codes for recognition; fall back to the code
// when the runtime cannot resolve a display name.
export function formatLanguageLabel(language: string, locale: string, t: TFunction): string {
  if (language === 'auto') return t('translation.languages.autoDetect')
  try {
    const name = new Intl.DisplayNames([locale], { type: 'language' }).of(language)
    if (name && name !== language) return name
  } catch {
    // Unknown/invalid code: fall through to the uppercase code.
  }
  return language.toUpperCase()
}

/** Keep progress terminal once a job has ended, even if a delayed event arrives. */
export function isTerminalTranslationProgress(status: string): boolean {
  return ['stored', 'ready', 'completed', 'needs-review', 'cancelled', 'failed'].includes(status)
}

// Older variants marked for formatting review remain available as saved reader documents.
export function formatStatusLabel(status: string, t: TFunction): string {
  const labels: Record<string, string> = {
    'loading-model': t('translation.progress.status.loadingModel'),
    starting: t('translation.progress.status.starting'),
    translating: t('translation.progress.status.translating'),
    'awaiting-review': t('translation.passageReview.title'),
    recovering: t('translation.progress.status.recovering'),
    validating: t('translation.progress.status.validating'),
    storing: t('translation.progress.status.storing'),
    ready: t('translation.progress.status.completed'),
    stored: t('translation.progress.status.completed'),
    completed: t('translation.progress.status.completed'),
    'needs-review': t('translation.status.saved'),
    failed: t('translation.status.translationFailed'),
    cancelled: t('translation.progress.status.cancelled'),
  }
  return labels[status] ?? status.charAt(0).toUpperCase() + status.slice(1)
}

/** Coverage comes from the saved variant and survives exhausted retries and app restarts. */
export function savedDraftLabel(retained: number | undefined, language: string, locale: string, t: TFunction): string {
  return retained
    ? t('translation.documents.partialDraft', { count: retained, language: formatLanguageLabel(language, locale, t) })
    : t('translation.documents.englishDraft')
}
