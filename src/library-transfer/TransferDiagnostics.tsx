import {
  useEffect,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import { RetryIcon } from '../components/icons'
import { TransferDisclosure } from './TransferDisclosure'
import {
  formatTransferDiagnosticReport,
  getTransferDiagnostics,
  type TransferDiagnosticSnapshot,
} from './libraryTransfer'

export function TransferDiagnostics({ active, revision }: { active: boolean;
  revision: string }) {
  const { t } = useTranslation()
  const [snapshot, setSnapshot] = useState<TransferDiagnosticSnapshot | null>(null)
  const [unavailable, setUnavailable] = useState(false)
  const [retry, setRetry] = useState(0)
  const [copy, setCopy] = useState<'copied' | 'copyFailed' | ''>('')
  useEffect(() => {
    let closed = false
    let pending = false
    const refresh = async () => {
      if (pending) {
        return
      }
      pending = true
      try {
        const next = await getTransferDiagnostics()
        if (!closed) {
          setSnapshot(next)
          setUnavailable(false)
        }
      } catch {
        if (!closed) {
          setUnavailable(true)
        }
      } finally {
        pending = false
      }
    }
    void refresh()
    const timer = active ? window.setInterval(() => {
      void refresh()
    }, 1000) : undefined
    return () => {
      closed = true
      window.clearInterval(timer)
    }
  }, [active, revision, retry])

  // The button shows "Copied" briefly, then returns to "Copy".
  useEffect(() => {
    if (copy !== 'copied') {
      return
    }
    const timer = window.setTimeout(() => setCopy(''), 2000)
    return () => window.clearTimeout(timer)
  }, [copy])

  const canCopyReport = Boolean(snapshot && !unavailable)
  const reportCopied = copy === 'copied'
  const loadingReport = !snapshot && !unavailable

  async function copyReport() {
    if (!canCopyReport) {
      return
    }
    try {
      const latest = await getTransferDiagnostics()
      if (!latest) {
        throw new Error('Diagnostics unavailable')
      }
      await navigator.clipboard.writeText(formatTransferDiagnosticReport(latest))
      setSnapshot(latest)
      setCopy('copied')
    } catch {
      setCopy('copyFailed')
    }
  }

  return <TransferDisclosure className="library-transfer-alternate library-transfer-diagnostics" title={t('libraryTransfer.diagnostics.showDetails')}>
    <div className="library-transfer-alternate-content library-transfer-diagnostics-content">
      {/* Keep the copy action ahead of the event list. */}
      <button type="button" className="app-dialog-cancel library-transfer-copy-report" disabled={!canCopyReport}
        aria-label={t('libraryTransfer.diagnostics.copyShort')} title={t('libraryTransfer.diagnostics.copy')} onClick={() => {
          void copyReport()
        }}>
        <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M9 9h11v11H9zM15 5V3H3v12h2" /></svg>
        <span aria-hidden="true">{t(reportCopied ? 'libraryTransfer.diagnostics.copied' : 'libraryTransfer.diagnostics.copyShort')}</span>
      </button>
      {/* Success shows on the button; screen readers hear it here. Failure needs the full sentence. */}
      {copy && <p role="status" className={reportCopied ? 'library-transfer-sr-only' : undefined}>{t(`libraryTransfer.diagnostics.${copy}`)}</p>}
      <p>{t('libraryTransfer.diagnostics.privacy')}</p>
      {unavailable && <div role="alert" className="library-transfer-panel-message"><p className="app-dialog-error">{t('libraryTransfer.diagnostics.unavailable')}</p>
        <button type="button" className="app-dialog-cancel" onClick={() => setRetry(value => value + 1)}><RetryIcon />{t('common.retry')}</button></div>}
      {snapshot && <>
        <div className="library-transfer-diagnostic-meta">
          <p dir="ltr">Papercut {snapshot.appVersion} · {snapshot.os} · {snapshot.arch} · {snapshot.protocol}{snapshot.build && ` · ${snapshot.build}`}</p>
          <p>{snapshot.dropped > 0 ? t('libraryTransfer.diagnostics.retained', {
            count: snapshot.events.length,
            dropped: snapshot.dropped,
          }) : t('libraryTransfer.diagnostics.eventCount', { count: snapshot.events.length })}</p>
        </div>
        {/* Newest first so live activity shows at the top; reversed keeps each event's chronological number. */}
        {snapshot.events.length > 0 && <ol className="library-transfer-diagnostic-events" dir="ltr" tabIndex={0} aria-label={t('libraryTransfer.diagnostics.events')} reversed>
          {[...snapshot.events].reverse().map((event, index) => {
            const timestamp = new Date(event.timestampMs).toISOString()
            return <li key={`${event.attempt}:${event.timestampMs}:${index}`}>
              <div className="library-transfer-diagnostic-event-header">
                <strong data-level={event.level}>{event.level.toUpperCase()}</strong>
                <time dateTime={timestamp}>{timestamp.replace('T', ' ')}</time>
              </div>
              <strong className="library-transfer-diagnostic-event-title">{event.phase} · {event.code}</strong>
              <div className="library-transfer-diagnostic-event-meta">#{event.attempt} · {event.role} · +{event.elapsedMs}ms
                {event.bytes !== null && ` · ${event.bytes}/${event.totalBytes ?? '—'} bytes`}
                {event.items !== null && ` · ${event.items}/${event.totalItems ?? '—'} items`}
                {event.port !== null && ` · ${event.addressScope} · port ${event.port}`}
                {event.requiredBytes !== null && ` · required ${event.requiredBytes} / available ${event.availableBytes ?? '—'} bytes`}
                {event.imported !== null && ` · imported ${event.imported} / skipped ${event.skipped ?? 0} / failed ${event.failed ?? 0}`}
                {event.ioKind && ` · ${event.ioKind}`}{event.osCode !== null && ` · OS ${event.osCode}`}</div>
            </li>
          })}
        </ol>}
      </>}
      {loadingReport && <p>{t('libraryTransfer.diagnostics.loading')}</p>}
    </div>
  </TransferDisclosure>
}
