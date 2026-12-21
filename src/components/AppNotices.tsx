import { useTranslation } from 'react-i18next'
import type {
  ActionNoticeState,
  useActionNotice,
} from '../hooks/useActionNotice'
import type { useTranslationManager } from '../translation/hooks/useTranslationManager'

/**
 * Only one live region should announce a notice. Keep dismissal in the same
 * priority order as the message so closing a PDF toast cannot clear an audio job.
 */
export function AppNotices({ pdfNotice, audiobookNotice, dismissAudiobookNotice, translation }: {
  pdfNotice: ReturnType<typeof useActionNotice>
  audiobookNotice: ActionNoticeState | null
  dismissAudiobookNotice: () => void
  translation: ReturnType<typeof useTranslationManager>
}) {
  const { t } = useTranslation()
  const notice = pdfNotice.noticeState ?? audiobookNotice ?? translation.actionNotice ?? (translation.showModelInstalledNotice ? {
    status: 'success' as const,
    message: t('translation.status.modelInstalledMessage'),
  } : null)
  return notice && <ActionNotice
    notice={notice}
    dismissLabel={pdfNotice.noticeState ? t('common.close')
      : audiobookNotice ? t('tts.audiobooks.dismissNotice')
        : translation.actionNotice ? t('common.close') : t('translation.status.dismissModelInstall')}
    onDismiss={pdfNotice.noticeState ? pdfNotice.dismissNotice
      : audiobookNotice ? dismissAudiobookNotice
        : translation.actionNotice ? translation.dismissActionNotice : translation.dismissModelInstalledNotice}
  />
}

function ActionNotice({ notice, dismissLabel, onDismiss }: {
  notice: ActionNoticeState
  dismissLabel: string
  onDismiss: () => void
}) {
  return (
    <div className={'app-action-toast app-action-toast-' + notice.status}
      role={notice.status === 'error' ? 'alert' : 'status'} aria-live="polite">
      <span dir="auto">{notice.message}</span>
      <button type="button" className="app-action-toast-dismiss"
        aria-label={dismissLabel} onClick={onDismiss}>×</button>
    </div>
  )
}

export function AppBusyOverlay({ message }: { message: string }) {
  return (
    <div
      className="app-busy-overlay"
      role="status"
      aria-live="polite"
      aria-label={message}
    >
      <div className="app-busy-card">
        <span className="spinner" aria-hidden="true" />
        <span dir="auto">{message}</span>
      </div>
    </div>
  )
}
