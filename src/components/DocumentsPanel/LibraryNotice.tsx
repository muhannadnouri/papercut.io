import {
  useEffectEvent,
  useLayoutEffect,
  useRef,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'

export interface DocumentsPanelStatus {
  status: string
  message: ReactNode
  /** Keep Manage-owned operations with the controls that started them. */
  manageContext?: boolean
  onDismiss?: () => void
  onPause?: (paused: boolean) => void
}

const NOTICE_ICONS: Record<string, string | undefined> = {
  error: '!',
  warning: '!',
  info: 'i',
  cancelled: 'i',
  recognized: '✓',
  imported: '✓',
  deleted: '✓',
}

/** Keep a timed result visible while someone reads expanded details,
 * even after keyboard focus or the pointer leaves the disclosure. */
export function LibraryNotice({ item }: { item: DocumentsPanelStatus }) {
  const { t } = useTranslation()
  const notice = useRef<HTMLDivElement>(null)
  const icon = NOTICE_ICONS[item.status]
  const canPause = Boolean(item.onPause)
  const updatePause = (node: HTMLElement) => item.onPause?.(
    node.matches(':hover, :focus-within') || Boolean(node.querySelector('details[open]')),
  )
  const syncPause = useEffectEvent((node: HTMLElement) => updatePause(node))
  const release = useEffectEvent(() => item.onPause?.(false))
  useLayoutEffect(() => {
    const node = notice.current
    if (!node || !canPause) {
      return
    }
    const update = () => syncPause(node)
    update()
    node.addEventListener('toggle', update, true)
    return () => {
      node.removeEventListener('toggle', update, true)
      release()
    }
  }, [canPause])
  return item.message && item.status !== 'idle' ? (
    <div
      className={'document-import-status document-import-' + item.status}
      role={item.status === 'error' ? 'alert' : 'status'}
      onPointerEnter={() => item.onPause?.(true)}
      onPointerLeave={event => updatePause(event.currentTarget)}
      onFocus={() => item.onPause?.(true)}
      onBlur={event => updatePause(event.currentTarget)}
      ref={notice}
    >
      {icon && <span className="document-notice-icon" aria-hidden="true">{icon}</span>}
      <div className="document-import-status-content">{item.message}</div>
      {item.onDismiss && (
        <button
          type="button"
          className="document-import-dismiss"
          aria-label={t('library.status.dismissNotice')}
          title={t('common.close')}
          onClick={item.onDismiss}
        >
          &times;
        </button>
      )}
    </div>
  ) : null
}
