import { useTranslation } from 'react-i18next'

/** Keep the focused reader action mounted when Start becomes View Progress. */
export function TranslateDocumentControl({ active, onTranslate, onViewProgress }: {
  active: boolean
  onTranslate: () => void
  onViewProgress: () => void
}) {
  const { t } = useTranslation()
  const label = active
    ? t('translation.status.translationInProgress') + ' · ' + t('translation.request.viewProgress')
    : t('translation.request.title')
  return (
    <button type="button" className="reader-translate-btn"
      onClick={active ? onViewProgress : onTranslate}
      aria-haspopup={active ? undefined : 'dialog'} aria-label={label} title={label}>
      {active ? <span className="spinner" aria-hidden="true" /> : (
        <svg viewBox="0 0 24 24" className="find-icon" aria-hidden="true">
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18M12 3c2.4 2.5 3.7 5.5 3.7 9s-1.3 6.5-3.7 9c-2.4-2.5-3.7-5.5-3.7-9S9.6 5.5 12 3z" />
        </svg>
      )}
    </button>
  )
}
