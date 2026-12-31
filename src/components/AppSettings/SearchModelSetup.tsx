import {
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import { formatStorageSize } from '../../utils/formatUtils'
import { semanticSearchStatus } from '../../search-semantic/semanticSearchStatus'
import { SemanticSearchSetup } from '../../search-semantic/SemanticSearchSetup'
import type {
  DownloadProgress,
  ModelSelection,
  ProviderStatus,
  SemanticSearchController,
} from '../../search-semantic/useSemanticSearch'
import {
  ModelActionIcon,
  ModelsIcon,
} from '../icons'
import { AppDialog } from '../AppDialog/AppDialog'
import { ChevronIcon } from '../ChevronIcon/ChevronIcon'
import './SearchModelSetup.css'

interface CacheStatus {
  format: ModelSelection
  filesPresent: boolean
  hasStoredFiles: boolean
  expectedBytes: number
}

interface CacheSnapshot {
  status: ProviderStatus
  caches: CacheStatus[]
}

function useSearchCache(semantic: SemanticSearchController, { operationPending = false, switching = false } = {}) {
  const { t } = useTranslation()
  const [snapshot, setSnapshot] = useState<CacheSnapshot | null>(null)
  const [ready, setReady] = useState(false)
  const [progress, setProgress] = useState<DownloadProgress | null>(null)
  const [error, setError] = useState('')
  const [connecting, setConnecting] = useState(0)
  const mounted = useRef(false)
  const request = useRef(0)
  const refreshPending = useRef<Promise<CacheSnapshot> | null>(null)
  const { refresh: refreshSemantic, getDownloadProgress } = semantic
  useEffect(() => {
    void refreshSemantic()
  }, [refreshSemantic])

  const refresh = useCallback(async () => {
    if (refreshPending.current) {
      return refreshPending.current
    }
    const pending = (async () => {
      const current = ++request.current
      const status = await invoke<ProviderStatus>('search_embedding_status')
      const caches = status.compiled
        ? await invoke<CacheStatus[]>('search_embedding_cache_status') : []
      const result = {
        status,
        caches,
      }
      if (mounted.current && current === request.current) {
        setSnapshot(result)
      }
      return result
    })()
    refreshPending.current = pending
    try {
      return await pending
    } finally {
      refreshPending.current = null
    }
  }, [])

  useEffect(() => {
    mounted.current = true
    let closed = false
    let unlisten: (() => void) | undefined
    // Subscribe before reading status so opening settings cannot miss completion.
    void listen<DownloadProgress>('search-embedding-download-progress', ({ payload }) => {
      if (closed) {
        return
      }
      setProgress(payload)
      if (payload.phase !== 'downloading') {
        void refresh().catch((err: unknown) => {
          if (!closed) {
            setError(String(err))
          }
        })
      }
    }).then(async (stop) => {
      if (closed) {
        stop()
        return
      }
      unlisten = stop
      const pendingProgress = getDownloadProgress()
      if (pendingProgress) {
        setProgress(pendingProgress)
      }
      await refresh()
      if (!closed) {
        setReady(true)
      }
    }).catch((err: unknown) => {
      if (!closed) {
        setError(String(err))
      }
    })
    return () => {
      closed = true
      mounted.current = false
      unlisten?.()
    }
  }, [connecting, refresh, getDownloadProgress])

  const status = snapshot?.status
  const busy = operationPending || !!status?.downloadingFormat || !!status?.loadingFormat || semantic.busy
  const semanticActiveFormat = semantic.provider?.activeFormat
  const semanticBusy = semantic.busy

  // A poll started before cleanup cannot validate a new preference.
  const refreshAfterPending = useCallback(async () => {
    if (refreshPending.current) {
      await refreshPending.current
    }
    return refresh()
  }, [refresh])

  useEffect(() => {
    if (!ready || semanticBusy || switching) {
      return
    }
    void refreshAfterPending().catch((err: unknown) => {
      if (mounted.current) {
        setError(String(err))
      }
    })
  }, [ready, semanticBusy, semanticActiveFormat, semantic.enabled, switching, refreshAfterPending])

  useEffect(() => {
    if (!busy || !ready) {
      return
    }
    // ponytail: poll only while work is pending; a job history is unnecessary
    // until cache operations must survive more than one app process.
    const timer = window.setInterval(() => {
      void refresh().catch((err: unknown) => {
        if (mounted.current) {
          setError(String(err))
        }
      })
    }, 1000)
    return () => window.clearInterval(timer)
  }, [busy, ready, refresh])

  const errorRecovery = error && <>
    <p className="app-dialog-error" role="alert" dir="auto">{error}</p>
    <button type="button" className="app-settings-data-action search-cache-retry" onClick={() => {
      setError('')
      setReady(false)
      setConnecting((value) => value + 1)
    }}><ModelActionIcon action="retry" />{t('common.retry')}</button>
  </>

  return {
    snapshot,
    ready,
    status,
    busy,
    mounted,
    progress,
    setProgress,
    error,
    setError,
    errorRecovery,
    refresh,
    refreshAfterPending,
  }
}

function modelName(choice: ModelSelection) {
  return `multilingual-e5-${choice === 'base-float32' ? 'base' : choice === 'large-float32' ? 'large' : 'small'}`
}

function shortLabel(choice: ModelSelection) {
  return `${modelName(choice)} · ${choice === 'dynamic-int8' ? 'INT8' : 'FP32'}`
}

function precision(choice: ModelSelection, t: TFunction) {
  return t(choice === 'dynamic-int8' ? 'settings.searchModel.int8' : 'settings.searchModel.float32')
}

function formatLabel(choice: ModelSelection, t: TFunction) {
  return `${modelName(choice)} · ${precision(choice, t)}`
}

function useModelChange(semantic: SemanticSearchController) {
  const { t } = useTranslation()
  const [choice, setChoice] = useState<ModelSelection | null>(null)
  const [pending, setPending] = useState<ModelSelection>()
  const cache = useSearchCache(semantic, { switching: !!pending })
  const { ready, busy, status, snapshot, error, setError, refreshAfterPending } = cache
  const available = ready && !busy && !error && !semantic.statusError && !!semantic.provider?.compiled
  const canChoose = available && !pending
  const resident = semantic.provider?.activeFormat ?? status?.activeFormat
  const needsDisable = semantic.enabled || semantic.disableFailed || !!resident

  function choose(format: ModelSelection) {
    if (!canChoose || format === semantic.format) {
      return
    }
    if (needsDisable) {
      setChoice(format)
    } else {
      semantic.setFormat(format)
    }
  }

  const finishChange = useEffectEvent((target: ModelSelection, result: CacheSnapshot) => {
    const { status, caches } = result
    if (available && !semantic.enabled && !semantic.disableFailed && !semantic.error &&
      !semantic.provider?.activeFormat && !status.activeFormat && !status.loadingFormat && !status.downloadingFormat &&
      caches.some(item => item.format === target && item.filesPresent)) {
      semantic.setFormat(target)
    }
    setPending(undefined)
  })

  // Disable catches errors. Wait for idle state, then validate the target on a new read.
  useEffect(() => {
    if (!pending || busy) {
      return
    }
    let cancelled = false
    void refreshAfterPending().then(result => {
      if (!cancelled) {
        finishChange(pending, result)
      }
    }).catch((err: unknown) => {
      if (!cancelled) {
        setError(String(err))
        setPending(undefined)
      }
    })
    return () => {
      cancelled = true
    }
  }, [pending, busy, refreshAfterPending, setError])

  const confirmation = choice && <AppDialog title={t('settings.searchModel.changeTitle')}
    className="search-model-confirmation" onCancel={() => setChoice(null)}
    actions={<>
      <button type="button" className="app-dialog-cancel" onClick={() => setChoice(null)}>{t('common.cancel')}</button>
      <button type="button" className="app-dialog-submit" disabled={!canChoose || !snapshot?.caches.some(item => item.format === choice && item.filesPresent)}
        onClick={() => {
          setPending(choice)
          setChoice(null)
          void semantic.setEnabled(false)
        }}>{t('settings.searchModel.confirmChange')}</button>
    </>}>
    <div className="search-model-panel">
      <bdi>{formatLabel(resident ?? semantic.format, t)}</bdi>
      <span aria-hidden="true">↓</span>
      <strong><bdi>{formatLabel(choice, t)}</bdi></strong>
    </div>
    <p>{t('settings.searchModel.changeEffect')}</p>
    <p>{t('settings.searchModel.changeIndex')}</p>
  </AppDialog>
  return {
    cache,
    pending,
    choose,
    canChoose,
    confirmation,
  }
}

function useRemovalControls() {
  const { t } = useTranslation()
  const [removal, setRemoval] = useState<'model' | 'index' | null>(null)
  const setup = useRef<HTMLElement>(null)
  const removalReturnFocus = useRef<HTMLButtonElement | null>(null)
  // Move focus only after the confirmation or its hidden trigger becomes visible.
  useEffect(() => {
    if (removal) {
      setup.current?.querySelector<HTMLButtonElement>('.search-removal-confirmation button')?.focus()
    } else {
      removalReturnFocus.current?.focus()
    }
    removalReturnFocus.current = null
  }, [removal])

  /** Share the action row, but keep confirmation outside it and removal apart from preparation. */
  function removalControls(kind: 'model' | 'index', allowed: boolean, onConfirm: () => void, preparation?: ReactNode) {
    const label = t(kind === 'model' ? 'common.removeModel' : 'settings.semantic.remove')
    return <div className="search-removal-controls">
      <div className="search-model-actions search-removal-actions">
        {removal !== kind && preparation}
        <button type="button" className="app-settings-data-action search-remove-confirm" hidden={removal === kind} disabled={!allowed}
          onClick={() => {
            if (allowed) {
              setRemoval(kind)
            }
          }}><ModelActionIcon action="remove" />{label}</button>
      </div>
      {removal === kind && <div className="search-removal-confirmation" aria-live="polite" role="group" aria-label={label}>
        <p>{t(kind === 'model' ? 'settings.searchModel.confirmRemove' : 'settings.semantic.confirmRemove')}</p>
        <div className="search-model-actions">
          <button type="button" className="app-settings-data-action" onClick={(event) => {
            removalReturnFocus.current = event.currentTarget.closest('.search-removal-controls')?.querySelector<HTMLButtonElement>('.search-removal-actions .search-remove-confirm') ?? null
            setRemoval(null)
          }}><ModelActionIcon action="cancel" />{t('common.cancel')}</button>
          <button type="button" className="app-settings-data-action search-remove-confirm" disabled={!allowed}
            onClick={() => {
              // Keep confirmation in its owning section, without a nested modal/focus trap.
              if (!allowed) {
                return
              }
              // Focus stays on a surviving control when confirmation or an empty off-index disappears.
              setup.current?.querySelector<HTMLElement>(kind === 'index'
                ? 'input[role="switch"]:not(:disabled), .search-model-management > summary'
                : '.search-model-file-row button[aria-expanded=true]')?.focus()
              onConfirm()
              setRemoval(null)
            }}><ModelActionIcon action="remove" />{label}</button>
        </div>
      </div>}
    </div>
  }

  return {
    setup,
    removalControls,
    setRemoval,
  }
}

export function SearchModelDownloads({ semantic, initialFormat, onSearchSettings, onPrepared }: {
  semantic: SemanticSearchController;
  initialFormat?: ModelSelection;
  onSearchSettings?: () => void
  onPrepared?: (format: ModelSelection) => void
}) {
  const { t } = useTranslation()
  const [format, setFormat] = useState(semantic.provider?.downloadingFormat ?? initialFormat ?? semantic.downloadFailure?.format ?? semantic.format)
  const [panel, setPanel] = useState<'options' | 'prepare' | null>(initialFormat ? 'options' : null)
  const [consent, setConsent] = useState(false)
  const [operation, setOperation] = useState<'download' | 'remove' | null>(null)
  const [message, setMessage] = useState<'' | 'verified' | 'removed' | 'cancelled'>('')
  const action = useRef(false)
  const [cancelling, setCancelling] = useState(false)
  const searchCache = useSearchCache(semantic, { operationPending: !!operation })
  const { snapshot, ready, status, busy, mounted, progress, setProgress, error, setError, errorRecovery, refresh } = searchCache
  const { setup, removalControls, setRemoval } = useRemovalControls()
  const cache = snapshot?.caches.find((item) => item.format === format)
  const loaded = semantic.provider?.activeFormat === format || status?.activeFormat === format
  const protectedFormat = loaded || (semantic.enabled && semantic.format === format)
  const canChange = ready && !!status?.compiled && !busy && !protectedFormat
  const consentInput = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (panel === 'prepare') {
      consentInput.current?.focus()
    }
  }, [panel])
  const focusRow = useRef(initialFormat)
  useEffect(() => {
    if (ready && !busy && focusRow.current) {
      setup.current?.querySelector<HTMLButtonElement>(`button[value="${focusRow.current}"]`)?.focus()
      focusRow.current = undefined
    }
  }, [ready, busy, setup])

  async function run(kind: 'download' | 'remove') {
    if (action.current || !ready || !status?.compiled || busy || !cache || protectedFormat) {
      return
    }
    if (kind === 'download' && (!consent || !panel)) {
      return
    }
    if (kind === 'remove' && (!cache.hasStoredFiles || status.activeFormat === format)) {
      return
    }
    action.current = true
    setOperation(kind)
    setProgress(null)
    setMessage('')
    setError('')
    setCancelling(false)
    try {
      await invoke(kind === 'download' ? 'search_embedding_download' : 'search_embedding_remove', { format })
      if (mounted.current) {
        setMessage(kind === 'download' ? 'verified' : 'removed')
        setPanel(null)
        if (kind === 'download' && !cache.filesPresent) {
          onPrepared?.(format)
        }
      }
    } catch (err) {
      if (mounted.current) {
        if (kind === 'download' && String(err) === 'Embedding download cancelled') {
          setMessage('cancelled')
        } else {
          setError(String(err))
        }
      }
    } finally {
      try {
        await refresh()
      } catch (err) {
        if (mounted.current) {
          setError(String(err))
        }
      }
      action.current = false
      if (mounted.current) {
        focusRow.current = format
        setOperation(null)
        setCancelling(false)
        setConsent(false)
      }
    }
  }

  async function cancel() {
    if (cancelling || !status?.downloadingFormat) {
      return
    }
    setCancelling(true)
    setError('')
    try {
      await invoke('search_embedding_cancel_download')
      await refresh()
    } catch (err) {
      if (mounted.current) {
        setError(String(err))
        setCancelling(false)
      }
    }
  }

  const percent = progress && progress.totalBytes > 0
    ? Math.min(100, Math.max(0, Math.floor(progress.downloadedBytes / progress.totalBytes * 100))) : null
  const downloading = status?.downloadingFormat
  const matchingProgress = progress?.format === downloading ? progress : null
  const workFormat = downloading ?? (operation && format)
  // Native byte progress does not report the verification phase separately.
  const workLabel = operation === 'remove' ? 'removing'
    : matchingProgress?.phase === 'downloading' && percent !== null && percent < 100 ? 'transferring'
      : snapshot?.caches.find(item => item.format === workFormat)?.filesPresent && matchingProgress?.phase !== 'downloading' ? 'verifying' : 'working'

  function toggleFiles(choice: ModelSelection) {
    if (busy || action.current) {
      return
    }
    setPanel(choice === format && panel ? null : 'options')
    setFormat(choice)
    setConsent(false)
    setRemoval(null)
    setMessage('')
    setProgress(null)
  }

  const preparation = cache && <div className="search-file-preparation">
    <dl className="search-model-metadata">
      <dt>{t('settings.searchModel.downloadSize')}</dt>
      <dd>{formatStorageSize(cache.expectedBytes) ?? '—'}
        <span className="search-model-reserve">{t('settings.searchModel.reserve')}</span>
      </dd>
    </dl>
    {format !== 'float32' && format !== 'dynamic-int8' && <p>{t('settings.searchModel.largerWarning')}</p>}
    {format === 'dynamic-int8' && <p>{t('settings.searchModel.int8Warning')}</p>}
    <label className="search-model-consent">
      <input ref={consentInput} type="checkbox" checked={consent} disabled={!canChange} onChange={(event) => setConsent(event.target.checked)} />
      <span>{t('settings.searchModel.consent')}</span>
    </label>
    <button type="button" className="app-settings-data-action search-action-primary" disabled={!canChange || !consent}
      onClick={() => void run('download')}>
      <ModelActionIcon action={cache.filesPresent ? 'verify' : 'download'} />
      {t(cache.filesPresent ? 'common.verify' : 'settings.searchModel.download')}
    </button>
  </div>

  const activity = <div className="manage-models-progress search-download-progress">
    <p role="status" aria-live="polite">{t(`settings.searchModel.${cancelling ? 'cancelling' : workLabel}`)}</p>
    {downloading && <>
      <progress aria-label={t('settings.searchModel.progress')} max={100}
        value={matchingProgress && percent !== null ? percent : undefined} />
      {matchingProgress && percent !== null && <span>{percent}%</span>}
      <div className="search-model-actions">
        <button type="button" className="app-settings-data-action" disabled={cancelling} onClick={() => void cancel()}>
          <ModelActionIcon action="cancel" />{t('settings.searchModel.cancel')}
        </button>
      </div>
    </>}
  </div>

  function fileRow(item: CacheStatus) {
    const id = item.format
    const active = semantic.provider?.activeFormat === id || status?.activeFormat === id
    const protectedFiles = active || (semantic.enabled && semantic.format === id)
    const stored = item.hasStoredFiles || item.filesPresent
    const working = workFormat === id
    const current = format === id
    const expanded = current && !!panel && !protectedFiles && !working
    const verified = current && item.filesPresent && message === 'verified'
    const label = t(stored ? 'settings.searchModel.fileOptions' : 'common.download')
    return <div className="manage-models-row search-model-file-row" key={id} data-format={id}
      role="group" aria-label={shortLabel(id)} aria-busy={working}>
      <div className="manage-models-info">
        <div className="manage-models-heading">
          <strong><bdi>{shortLabel(id)}</bdi></strong>
          {protectedFiles && <span className="search-model-verified">{t(active ? 'settings.searchModel.active' : 'settings.searchModel.selected')}</span>}
        </div>
        <small>{formatStorageSize(item.expectedBytes) ?? '—'}</small>
        {!working && !active && stored && <small className={verified ? 'search-model-verified' : ''} role="status">
          {verified && <ModelActionIcon action="verify" />}
          {t(verified ? 'settings.searchModel.verified' : item.filesPresent ? 'settings.searchModel.downloaded' : 'settings.searchModel.incomplete')}
        </small>}
      </div>
      {protectedFiles && !item.filesPresent && !working && <p className="manage-models-progress">
        {t('settings.searchModel.turnOffToDownload')}
      </p>}
      {!protectedFiles && !working && <div className="manage-models-actions">
        <button type="button" value={id} aria-expanded={expanded} aria-label={label + ': ' + shortLabel(id)}
          disabled={busy} onClick={() => toggleFiles(id)}>
          {!stored && <ModelActionIcon action="download" />}{label}
          {stored && <ChevronIcon direction={expanded ? 'up' : 'down'} />}
        </button>
      </div>}
      {working && activity}
      {expanded && <div className="manage-models-progress">
        {item.filesPresent && <p>{t('settings.searchModel.present')}</p>}
        {panel === 'prepare' || !stored ? preparation : removalControls('model', canChange && item.hasStoredFiles,
          () => void run('remove'), item.filesPresent && <button type="button" className="app-settings-data-action"
            disabled={!canChange} onClick={() => {
              setPanel('prepare')
            }}><ModelActionIcon action="verify" />{t('settings.searchModel.verify')}</button>)}
      </div>}
      {current && message === 'removed' && <p className="manage-models-progress" role="status">{t('settings.searchModel.removed')}</p>}
      {!busy && !error && ((current && message === 'cancelled') || (progress?.format === id && progress.phase === 'cancelled')) &&
        <p className="manage-models-progress" role="status">{t('settings.searchModel.cancelled')}</p>}
      {!busy && semantic.downloadFailure?.format === id && !error &&
        <p className="manage-models-progress" role="alert" dir="auto">{semantic.downloadFailure.message || t('settings.searchModel.failed')}</p>}
    </div>
  }

  return <section ref={setup} className="manage-models-group search-model-setup" aria-label={t('settings.semantic.title')}>
    <div className="search-model-file-heading">
      <h3>{t('settings.semantic.title')}</h3>
      {onSearchSettings && <button type="button" className="app-settings-data-action" aria-haspopup="dialog"
        onClick={onSearchSettings}>{t('search.conceptual.openSettings')}<ChevronIcon direction="end" /></button>}
    </div>
    {!ready && <p role="status">{t('settings.searchModel.loading')}</p>}
    {ready && !status?.compiled && <p>{t('settings.searchModel.unavailable')}</p>}
    {ready && status?.compiled && snapshot?.caches.map(fileRow)}
    {errorRecovery}
  </section>
}

export function SearchModelSetup({ semantic, onManageModels, focusFormat }: { semantic: SemanticSearchController;
  focusFormat?: ModelSelection;
  onManageModels?: (format?: ModelSelection) => void }) {
  const { t } = useTranslation()
  const { cache: searchCache, pending, choose, canChoose, confirmation } = useModelChange(semantic)
  const { snapshot, ready, status, errorRecovery } = searchCache
  const busy = searchCache.busy || !!pending
  const { setup, removalControls } = useRemovalControls()
  const returnFormat = useRef(focusFormat)
  useEffect(() => {
    if (!ready || busy || !returnFormat.current) {
      return
    }
    const row = setup.current?.querySelector<HTMLButtonElement>(`.search-model-choice[value="${returnFormat.current}"]`)
    const details = row?.closest('details')
    if (row && details) {
      details.open = true
      row.focus()
    }
    returnFormat.current = undefined
  }, [ready, busy, setup])
  useEffect(() => {
    const section = setup.current
    const body = section?.closest<HTMLElement>('.app-dialog-body')
    if (!section || !body) {
      return
    }
    let frame = 0
    function clampAfterCollapse(event: Event) {
      if (event.target instanceof HTMLDetailsElement && !event.target.open && body) {
        cancelAnimationFrame(frame)
        // WebKit can retain the pre-collapse scroll offset until the next layout.
        frame = requestAnimationFrame(() => {
          body.scrollTop = Math.min(body.scrollTop, Math.max(0, body.scrollHeight - body.clientHeight))
        })
      }
    }
    section.addEventListener('toggle', clampAfterCollapse, true)
    return () => {
      section.removeEventListener('toggle', clampAfterCollapse, true)
      cancelAnimationFrame(frame)
    }
  }, [setup])
  const format = semantic.format
  const cache = snapshot?.caches.find((item) => item.format === format)
  const loaded = semantic.provider?.activeFormat === format || status?.activeFormat === format
  const previousFormat = useRef(format)
  const previousTarget = useRef(pending)
  useEffect(() => {
    const changed = previousFormat.current !== format
    const target = previousTarget.current
    previousFormat.current = format
    previousTarget.current = pending
    const section = setup.current
    if (!section || pending || (!changed && !target)) {
      return
    }
    // The confirmation closes while its opener is disabled. Respect subsequent Tab moves.
    if (target && document.activeElement !== document.body) {
      return
    }
    const fallback = section.querySelector<HTMLElement>('input[role="switch"]:not(:disabled), .search-model-management > summary')
    const recovery = !changed && section.querySelector<HTMLElement>(
      `.search-cache-retry, .search-status-recovery button, details[open] .search-model-choice[value="${target}"]:not(:disabled)`,
    )
    ;(recovery || fallback)?.focus()
  }, [format, pending, setup])
  const loadingModel = semanticSearchStatus(semantic) === 'loading'
  const small = format === 'float32' || format === 'dynamic-int8'
  const canRemoveIndex = !busy && !semantic.statusError && !!semantic.provider?.compiled && !!semantic.index?.hasStoredIndex

  const manageModels = onManageModels && status?.compiled && (
    <button type="button" className="app-settings-data-action" aria-haspopup="dialog" onClick={() => onManageModels()}>
      <ModelsIcon className="app-settings-data-icon" />{t('common.manageModels')}
    </button>
  )
  const missingEnabled = semantic.enabled && !loaded && !cache?.filesPresent
  const modelDownloadRequired = !cache?.filesPresent && !semantic.enabled

  const modelControls = ready && status?.compiled && <details className="search-model-panel search-model-management" open={loadingModel || (!loaded && !cache?.filesPresent)}>
    <summary className="setup-advanced-summary"><ChevronIcon direction="end" />{t('settings.searchModel.selection')}
      {loadingModel && <span className="search-model-phase" role="status" aria-live="polite">
        <span className="spinner" aria-hidden="true" />{t('settings.searchModel.loadingModel')}
      </span>}
      {(loaded || cache?.filesPresent) && <span className="search-model-summary-status" role="status">{formatLabel(format, t)} · {t(loaded ? 'settings.searchModel.loaded' : 'settings.searchModel.stored')}</span>}
    </summary>
    <div className="search-model-choices">
      {snapshot?.caches.map(item => {
        const selected = item.format === format
        const active = semantic.provider?.activeFormat === item.format
        const missing = !item.filesPresent && !active
        const protectedMissing = selected && missingEnabled
        return <button type="button" key={item.format} className="search-model-choice" value={item.format}
          aria-current={selected} aria-haspopup={missing || semantic.enabled || loaded ? 'dialog' : undefined}
          disabled={!canChoose || protectedMissing || (missing && !onManageModels)}
          onClick={() => missing ? onManageModels?.(item.format) : choose(item.format)}>
          <span aria-hidden="true">{selected && '✓'}</span>
          <span><bdi>{modelName(item.format)}</bdi><small>{precision(item.format, t)}</small></span>
          <span className={active ? 'search-model-verified' : undefined}>
            {missing && !protectedMissing && <ModelActionIcon action="download" />}
            {t(active ? 'settings.searchModel.active' : protectedMissing ? 'settings.searchModel.missing' : missing ? 'common.download' : selected ? 'settings.searchModel.selected' : 'settings.searchModel.downloaded')}
          </span>
        </button>
      })}
    </div>
    {missingEnabled && <p role="status">{t('settings.searchModel.turnOffToDownload')}</p>}
    {!small && <p>{t('settings.searchModel.largerWarning')}</p>}
    <p className="search-model-guidance">
      <svg className="app-settings-data-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
        <circle cx="12" cy="12" r="9" /><path d="M12 11v6m0-10v1" />
      </svg>
      <span>{t('settings.searchModel.switchHint')}</span>
    </p>
    {format === 'dynamic-int8' && <p>{t('settings.searchModel.int8Warning')}</p>}
    {!modelDownloadRequired && manageModels}
  </details>

  return (
    <section ref={setup} className="app-settings-section search-model-setup" aria-label={t('settings.semantic.title')}>
      {!ready && <p role="status">{t('settings.searchModel.loading')}</p>}
      {ready && !status?.compiled && <p>{t('settings.searchModel.unavailable')}</p>}
      {errorRecovery}
      {confirmation}
      {ready
        ? <SemanticSearchSetup semantic={semantic} cachePresent={!!cache?.filesPresent} cacheBusy={busy} downloadAction={manageModels} indexMaintenance={(actions) => removalControls('index', canRemoveIndex, () => {
          void semantic.remove()
        }, actions)}>
          {modelControls}
        </SemanticSearchSetup>
        : modelControls}
      {ready && status?.compiled && <details className="search-model-panel">
        <summary className="setup-advanced-summary"><ChevronIcon direction="end" />{t('settings.searchModel.details')}</summary>
        <h4>{t('settings.searchModel.matchingTitle')}</h4>
        <p>{t('search.conceptual.description')} {t('search.conceptual.matchingDetails')}</p>
        <h4>{t('settings.searchModel.resourcesTitle')}</h4>
        <p>{t('settings.searchModel.resources')}</p>
        <h4>{t('settings.searchModel.savedWorkTitle')}</h4>
        <p>{t('settings.semantic.recovery')}</p>
        <p>{t('settings.searchModel.recovery')}</p>
      </details>}
    </section>
  )
}
