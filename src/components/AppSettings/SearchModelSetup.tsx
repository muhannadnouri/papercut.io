import {
  useCallback,
  useId,
  useEffect,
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
import { ChevronIcon } from '../ChevronIcon/ChevronIcon'
import './SearchModelSetup.css'

interface CacheStatus {
  format: ModelSelection
  filesPresent: boolean
  hasStoredFiles: boolean
  expectedBytes: number
}
function useSearchCache(semantic: SemanticSearchController, operationPending = false) {
  const { t } = useTranslation()
  const [snapshot, setSnapshot] = useState<{ status: ProviderStatus;
    caches: CacheStatus[] } | null>(null)
  const [ready, setReady] = useState(false)
  const [progress, setProgress] = useState<DownloadProgress | null>(null)
  const [error, setError] = useState('')
  const [connecting, setConnecting] = useState(0)
  const mounted = useRef(false)
  const request = useRef(0)
  const refreshPending = useRef<Promise<void> | null>(null)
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
      if (mounted.current && current === request.current) {
        setSnapshot({
          status,
          caches,
        })
      }
    })()
    refreshPending.current = pending
    try {
      await pending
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

  useEffect(() => {
    if (!ready || semanticBusy) {
      return
    }
    // Fast native operations can finish before the poll fires; refresh cache controls too.
    void refresh().catch((err: unknown) => {
      if (mounted.current) {
        setError(String(err))
      }
    })
  }, [ready, semanticBusy, semanticActiveFormat, refresh])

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
    <button type="button" className="app-settings-data-action" onClick={() => {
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
  }
}

function formatLabel(choice: ModelSelection, t: TFunction) {
  return `multilingual-e5-${choice === 'base-float32' ? 'base' : choice === 'large-float32' ? 'large' : 'small'} · ${t(choice === 'dynamic-int8' ? 'settings.searchModel.int8' : 'settings.searchModel.float32')}`
}

function modelSelectionFields(format: ModelSelection, canChange: boolean, selectFormat: (choice: ModelSelection) => void, t: TFunction, descriptionId?: string) {
  const small = format === 'float32' || format === 'dynamic-int8'
  return <div className="search-model-selection">
    <label className="search-model-field model-setup-field">
      <span>{t('settings.searchModel.model')}</span>
      <select className="model-setup-select" aria-describedby={descriptionId} aria-label={t('settings.searchModel.model')} value={small ? 'float32' : format} disabled={!canChange}
        onChange={(event) => selectFormat(event.target.value as ModelSelection)}>
        <option value="float32">multilingual-e5-small</option>
        <option value="base-float32">multilingual-e5-base</option>
        <option value="large-float32">multilingual-e5-large</option>
      </select>
    </label>
    <label className="search-model-field model-setup-field">
      <span>{t('settings.searchModel.format')}</span>
      <select className="model-setup-select" aria-describedby={descriptionId} aria-label={t('settings.searchModel.format')} value={format} disabled={!canChange || !small}
        onChange={(event) => selectFormat(event.target.value as ModelSelection)}>
        <option value={small ? 'float32' : format}>{t('settings.searchModel.float32')}</option>
        {small && <option value="dynamic-int8">{t('settings.searchModel.int8')}</option>}
      </select>
    </label>
  </div>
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
        {preparation}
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
                : '.search-model-management > summary')?.focus()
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

export function SearchModelDownloads({ semantic }: { semantic: SemanticSearchController }) {
  const { t } = useTranslation()
  const [format, setFormat] = useState(semantic.provider?.downloadingFormat ?? semantic.downloadFailure?.format ?? semantic.format)
  const [consent, setConsent] = useState(false)
  const [operation, setOperation] = useState<'download' | 'remove' | null>(null)
  const [message, setMessage] = useState<'' | 'verified' | 'removed' | 'cancelled'>('')
  const action = useRef(false)
  const [cancelling, setCancelling] = useState(false)
  const { snapshot, ready, status, busy, mounted, progress, setProgress, error, setError, errorRecovery, refresh } = useSearchCache(semantic, !!operation)
  const { setup, removalControls, setRemoval } = useRemovalControls()
  const cache = snapshot?.caches.find((item) => item.format === format)
  const loaded = semantic.provider?.activeFormat === format || status?.activeFormat === format
  const protectedFormat = loaded || (semantic.enabled && semantic.format === format)
  const canSelect = !!(ready && status?.compiled && !busy)
  const canChange = canSelect && !protectedFormat

  async function run(kind: 'download' | 'remove') {
    if (action.current || !ready || !status?.compiled || busy || !cache || protectedFormat) {
      return
    }
    if (kind === 'download' && !consent) {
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
  const preparingFiles = operation === 'download' || !!downloading
  // Byte events do not report native verification separately; retain an honest pending label.
  const workLabel = operation === 'remove' ? 'removing'
    : matchingProgress?.phase === 'downloading' && percent !== null && percent < 100 ? 'transferring'
      : (!downloading || downloading === format) && cache?.filesPresent && matchingProgress?.phase !== 'downloading' ? 'verifying' : 'working'
  const filesVerified = !!cache?.filesPresent && message === 'verified'
  const small = format === 'float32' || format === 'dynamic-int8'
  /** A different model or precision needs its own download consent; changing it starts no work. */
  function selectFormat(choice: ModelSelection) {
    if (!canSelect) {
      return
    }
    setFormat(choice)
    setConsent(false)
    setRemoval(null)
    setError('')
    setMessage('')
    setProgress(null)
  }

  const canRemoveModel = !!canChange && !!cache?.hasStoredFiles && status?.activeFormat !== format
  return <section ref={setup} className="manage-models-group search-model-setup" aria-label={t('settings.semantic.title')}>
    <h3>{t('settings.semantic.title')}</h3>
    {!ready && <p role="status">{t('settings.searchModel.loading')}</p>}
    {ready && !status?.compiled && <p>{t('settings.searchModel.unavailable')}</p>}
    {ready && status?.compiled && <div className="search-model-panel search-model-management">
      {(loaded || cache?.filesPresent) && <span role="status">{t(loaded ? 'settings.searchModel.loaded' : 'settings.searchModel.stored')}</span>}
      {modelSelectionFields(format, canSelect, selectFormat, t)}
      <dl className="search-model-metadata">
        <dt>{t('settings.searchModel.downloadSize')}</dt>
        <dd>{formatStorageSize(cache?.expectedBytes) ?? '—'}
          {!protectedFormat && <span className="search-model-reserve">{t('settings.searchModel.reserve')}</span>}
        </dd>
      </dl>
      {!small && <p>{t('settings.searchModel.largerWarning')}</p>}
      {format === 'dynamic-int8' && <p>{t('settings.searchModel.int8Warning')}</p>}
      {!loaded && !preparingFiles && operation !== 'remove' && <p className={`search-model-file-status${filesVerified ? ' search-model-verified' : ''}`} role="status">
        {filesVerified && <ModelActionIcon action="verify" />}
        <span>{t(cache?.filesPresent
          ? filesVerified ? 'settings.searchModel.verified' : 'settings.searchModel.present'
          : cache?.hasStoredFiles ? 'settings.searchModel.incomplete' : 'settings.searchModel.absent')}</span>
      </p>}
      {!protectedFormat && <label className="search-model-consent">
        <input type="checkbox" checked={consent} disabled={!canChange} onChange={(event) => setConsent(event.target.checked)} />
        <span>{t('settings.searchModel.consent')}</span>
      </label>}
      {protectedFormat && <p>{t('settings.searchModel.inUse')}</p>}
      {removalControls('model', canRemoveModel, () => {
        void run('remove')
      }, !protectedFormat &&
        <button type="button" className="app-settings-data-action search-action-primary" disabled={!canChange || !cache || !consent}
          onClick={() => {
            void run('download')
          }}>
          <ModelActionIcon action={cache?.filesPresent ? 'verify' : 'download'} />
          {t(cache?.filesPresent ? 'common.verify' : 'common.download')}
        </button>)}

      {(operation !== null || downloading) && <div className="search-download-progress">
        <p role="status" aria-live="polite">{t(`settings.searchModel.${cancelling ? 'cancelling' : workLabel}`)}</p>
        {downloading && <>
          <p>{formatLabel(downloading, t)}</p>
          <progress aria-label={t('settings.searchModel.progress')} max={100}
            value={matchingProgress && percent !== null ? percent : undefined} />
          {matchingProgress && percent !== null && <span>{percent}%</span>}
          <div className="search-model-actions">
            <button type="button" className="app-settings-data-action" disabled={cancelling}
              onClick={() => {
                void cancel()
              }}>
              <ModelActionIcon action="cancel" />{t('common.cancel')}
            </button>
          </div>
        </>}
      </div>}
      {message === 'removed' && <p role="status">{t('settings.searchModel.removed')}</p>}
      {!busy && (message === 'cancelled' || progress?.phase === 'cancelled') && !error && <p role="status">{t('settings.searchModel.cancelled')}</p>}
      {!busy && semantic.downloadFailure?.format === format && !error && <p role="alert" dir="auto">{semantic.downloadFailure?.format === format && semantic.downloadFailure.message || t('settings.searchModel.failed')}</p>}
      {errorRecovery}
    </div>}
    {(!ready || !status?.compiled) && errorRecovery}
  </section>
}

export function SearchModelSetup({ semantic, onManageModels }: { semantic: SemanticSearchController;
  onManageModels?: () => void }) {
  const { t } = useTranslation()
  const modelLockHintId = useId()
  const { snapshot, ready, status, busy, errorRecovery } = useSearchCache(semantic)
  const { setup, removalControls } = useRemovalControls()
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
  const modelLocked = semantic.enabled || loaded
  const canChange = !busy && !modelLocked
  const loadingModel = semanticSearchStatus(semantic) === 'loading'
  const small = format === 'float32' || format === 'dynamic-int8'
  const canRemoveIndex = !busy && !semantic.statusError && !!semantic.provider?.compiled && !!semantic.index?.hasStoredIndex

  const manageModels = onManageModels && status?.compiled && (
    <button type="button" className="app-settings-data-action" aria-haspopup="dialog" onClick={onManageModels}>
      <ModelsIcon className="app-settings-data-icon" />{t('common.manageModels')}
    </button>
  )
  const modelDownloadRequired = !cache?.filesPresent && !semantic.enabled

  const modelControls = ready && status?.compiled && <details className="search-model-panel search-model-management" open={loadingModel || (!loaded && !cache?.filesPresent)}>
    <summary className="setup-advanced-summary"><ChevronIcon direction="end" />{t('settings.searchModel.selection')}
      {loadingModel && <span className="search-model-phase" role="status" aria-live="polite">
        <span className="spinner" aria-hidden="true" />{t('settings.searchModel.loadingModel')}
      </span>}
      {(loaded || cache?.filesPresent) && <span className="search-model-summary-status" role="status">{formatLabel(format, t)} · {t(loaded ? 'settings.searchModel.loaded' : 'settings.searchModel.stored')}</span>}
    </summary>
    {modelSelectionFields(format, canChange, semantic.setFormat, t, modelLocked ? modelLockHintId : undefined)}
    {modelLocked && <p id={modelLockHintId}>{t('settings.searchModel.changeWhileOff')}</p>}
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
