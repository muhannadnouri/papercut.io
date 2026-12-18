import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type Ref,
  type RefObject,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import { AppSelect } from '../components/AppSelect/AppSelect'
import { AppDialog } from '../components/AppDialog/AppDialog'
import { ChevronIcon } from '../components/ChevronIcon/ChevronIcon'
import {
  CloseIcon,
  ExportIcon,
  ImportIcon,
  PairingCodeIcon,
  ReceiveIcon,
  RetryIcon,
  SearchIcon,
  SendIcon,
} from '../components/icons'
import {
  cancelNetworkTransfer,
  dismissNetworkTransfer,
  getNetworkTransferStatus,
  retryNetworkTransfer,
  startNetworkTransfer,
  isNetworkTransferActive,
  formatPairingCode,
  getTransferInterfaces,
  type TransferInterface,
  type TransferConnectionMode,
  type LibraryTransferNetworkStatus,
  exportLibrary,
  importLibrary,
  isLibraryTransferErrorPayload,
  listenLibraryTransferProgress,
  type LibraryTransferExportResult,
  type LibraryTransferImportResult,
  type LibraryTransferProgress,
} from './libraryTransfer'
import { listNativeSavedAudiobooks } from '../tts/api/nativeTts'
import type { SavedAudiobookRecord } from '../tts/storage/AudiobookLibrary'
import {
  isUserUploadUrl,
  upsertUserUpload,
} from '../tts/storage/UserUploads'
import { formatSavedAudiobookMetaParts } from '../tts/utils/format'
import {
  listUploadedDocuments,
  type UploadedDocument,
} from '../uploads/DocumentUploads'
import {
  filterTransferDocuments,
  updateScopedSelection,
} from './documentSelection'
import './LibraryTransferDialog.css'
import { TransferDiagnostics } from './TransferDiagnostics'
import { NearbySessions } from './NearbySessions'

interface LibraryTransferDialogProps {
  fallbackFocusRef?: RefObject<HTMLElement | null>
  onBack: () => void
  onClose: () => void
  onImported: () => void | Promise<void>
}

type TransferMode = 'send' | 'receive'
type TransferStatus =
  | { state: 'idle' }
  | { state: 'exporting' }
  | { state: 'importing' }

  | { state: 'exported';
    result: LibraryTransferExportResult }
  | { state: 'imported';
    result: LibraryTransferImportResult }
  | { state: 'error';
    message: string }

const DOCUMENT_FILTER_THRESHOLD = 20

export function LibraryTransferDialog({ onBack, onClose, onImported, fallbackFocusRef }: LibraryTransferDialogProps) {
  const { t, i18n } = useTranslation()
  const [mode, setMode] = useState<TransferMode | null>(null)
  const [showConnection, setShowConnection] = useState(false)
  const [fileMode, setFileMode] = useState(false)
  const [peerName, setPeerName] = useState('')
  const [selectingPeer, setSelectingPeer] = useState(false)
  const [status, setStatus] = useState<TransferStatus>({ state: 'idle' })
  const [progress, setProgress] = useState<LibraryTransferProgress | null>(null)
  const [progressUnavailable, setProgressUnavailable] = useState(false)
  const [documents, setDocuments] = useState<UploadedDocument[]>([])
  const [documentsLoaded, setDocumentsLoaded] = useState(false)
  const [documentsLoadFailed, setDocumentsLoadFailed] = useState(false)
  const [selectedDocumentIds, setSelectedDocumentIds] = useState<string[]>([])
  const [documentFilter, setDocumentFilter] = useState('')
  const [showSelectedDocuments, setShowSelectedDocuments] = useState(false)
  const [savedAudiobooks, setSavedAudiobooks] = useState<SavedAudiobookRecord[]>([])
  const [audiobooksState, setAudiobooksState] = useState<'loading' | 'ready' | 'failed'>('loading')
  const [selectedAudiobookIds, setSelectedAudiobookIds] = useState<string[]>([])
  const [networkStatus, setNetworkStatus] = useState<LibraryTransferNetworkStatus | null>(null)
  const [ownershipState, setOwnershipState] = useState<'loading' | 'failed' | 'ready'>('loading')
  const [dismissing, setDismissing] = useState(false)
  const [connectionMode, setConnectionMode] = useState<TransferConnectionMode>('push')
  const [starting, setStarting] = useState(false)
  const [networks, setNetworks] = useState<TransferInterface[]>([])
  const [networkId, setNetworkId] = useState('')
  const [networksLoading, setNetworksLoading] = useState(true)
  const [networkError, setNetworkError] = useState(false)
  const [port, setPort] = useState('53318')
  const [statusUnavailable, setStatusUnavailable] = useState(false)
  const [controlError, setControlError] = useState<string | null>(null)
  const [cancelling, setCancelling] = useState(false)
  const [retrying, setRetrying] = useState(false)
  const contentRequest = useRef(0)
  const audiobookRequest = useRef(0)
  const networkRequest = useRef(0)
  const pollRevision = useRef(0)
  const operationAttempt = useRef(0)
  const appliedResult = useRef<number | null>(null)
  const alive = useRef(true)
  const stepHeading = useRef<HTMLHeadingElement>(null)
  const networkSettings = useRef<HTMLDetailsElement>(null)
  // Open Network Settings when there is nothing usable, but never close it: Refresh briefly clears the network.
  useEffect(() => {
    if ((!networkId && !networksLoading) || networkError) {
      networkSettings.current?.setAttribute('open', '')
    }
  })
  const validPort = /^\d+$/.test(port) && Number(port) >= 1024 && Number(port) <= 65535
  const listening = (mode === 'receive') === (connectionMode === 'push')
  const portHelpId = useId()
  const [sourceAddress, setSourceAddress] = useState('')
  const [pairingCode, setPairingCode] = useState('')
  const validCode = /^[2-9A-HJ-NP-Z]{12}$/.test(pairingCode.replaceAll('-', ''))
  const validConnection = !selectingPeer && Boolean(networkId) && (listening ? validPort : Boolean(sourceAddress.trim() && validCode))
  const selectionHelpId = useId()
  const exportPrivacyId = useId()
  const connectionHelpId = useId()
  const stepId = useId()
  const operationBusy = ['exporting', 'importing'].includes(status.state)
  const networkActive = isNetworkTransferActive(networkStatus)
  const networkSessionId = networkStatus?.id
  const networkFlowVisible = starting || Boolean(networkStatus && networkStatus.state !== 'cancelled')
  const importRefreshPending = networkStatus?.state === 'complete' && networkStatus.role === 'receiver'
    && Boolean(networkStatus.result) && status.state !== 'imported'
  const busy = operationBusy || starting || networkActive || importRefreshPending || dismissing || ownershipState !== 'ready'
  const completed = status.state === 'imported' || networkStatus?.state === 'complete'
  useEffect(() => {
    stepHeading.current?.focus()
  }, [mode, showConnection, fileMode, networkFlowVisible, completed])
  const locale = i18n.resolvedLanguage ?? i18n.language
  const technicalT = i18n.getFixedT('en')
  const requiredDocumentIds = useMemo(() => {
    const documentIdByUrl = new Map(documents.map((document) => [document.url, document.id]))
    return new Set(savedAudiobooks
      .filter((record) => selectedAudiobookIds.includes(record.id))
      .map((record) => documentIdByUrl.get(record.documentUrl))
      .filter((id): id is string => Boolean(id)))
  }, [documents, savedAudiobooks, selectedAudiobookIds])
  const effectiveDocumentIds = useMemo(() => {
    const selected = new Set(selectedDocumentIds)
    requiredDocumentIds.forEach((id) => selected.add(id))
    return documents.filter((document) => selected.has(document.id)).map((document) => document.id)
  }, [documents, requiredDocumentIds, selectedDocumentIds])
  const filteredDocuments = useMemo(() => filterTransferDocuments(
    documents,
    documentFilter,
    locale,
    effectiveDocumentIds,
    showSelectedDocuments,
  ), [documentFilter, documents, effectiveDocumentIds, locale, showSelectedDocuments])
  const documentFilterActive = documentFilter.trim().length > 0
  const scopedDocumentIds = filteredDocuments.map((document) => document.id)
  const allScopedDocumentsSelected = scopedDocumentIds.length > 0
    && scopedDocumentIds.every((id) => selectedDocumentIds.includes(id))
  const anyScopedDocumentsSelected = scopedDocumentIds
    .some((id) => selectedDocumentIds.includes(id))
  const hasContent = effectiveDocumentIds.length > 0 || selectedAudiobookIds.length > 0
  const sendSelectionReady = documentsLoaded && !documentsLoadFailed
  const selectionEmpty = sendSelectionReady && !hasContent && audiobooksState !== 'loading'
  const loadAudiobooks = useCallback(async () => {
    const request = ++audiobookRequest.current
    setAudiobooksState('loading')
    try {
      const next = await listNativeSavedAudiobooks()
      if (audiobookRequest.current === request) {
        setSavedAudiobooks(next)
        setAudiobooksState('ready')
      }
    } catch {
      if (audiobookRequest.current === request) {
        setAudiobooksState('failed')
      }
    }
  }, [])

  const loadContent = useCallback(async () => {
    const request = ++contentRequest.current
    setDocumentsLoaded(false)
    setDocumentsLoadFailed(false)
    setDocuments([])
    setSavedAudiobooks([])
    setSelectedDocumentIds([])
    setSelectedAudiobookIds([])
    void loadAudiobooks()
    try {
      const next = await listUploadedDocuments()
      if (contentRequest.current === request) {
        setDocuments(next)
      }
    } catch {
      if (contentRequest.current === request) {
        setDocumentsLoadFailed(true)
      }
    } finally {
      if (contentRequest.current === request) {
        setDocumentsLoaded(true)
      }
    }
  }, [loadAudiobooks])

  const loadNetworks = useCallback(async () => {
    const request = ++networkRequest.current
    setNetworksLoading(true)
    setNetworkError(false)
    setNetworks([])
    setNetworkId('')
    setSourceAddress('')
    setPairingCode('')
    setPeerName('')
    try {
      const next = await getTransferInterfaces()
      if (networkRequest.current !== request) {
        return
      }
      setNetworks(next)
      const automatic = next.filter(network => network.automatic)
      if (automatic.length === 1) {
        setNetworkId(automatic[0].id)
      }
      if (!next.length) {
        setNetworkError(true)
      }
    } catch {
      if (networkRequest.current === request) {
        setNetworkError(true)
      }
    } finally {
      if (networkRequest.current === request) {
        setNetworksLoading(false)
      }
    }
  }, [])

  useEffect(() => {
    void loadNetworks()
  }, [loadNetworks])

  useEffect(() => {
    let unlisten: (() => void) | undefined
    let disposed = false
    void listenLibraryTransferProgress((next) => {
      if (disposed || next.operation === 'receive') {
        return
      }
      setProgress(next)
    })
      .then((stop) => {
        if (disposed) {
          stop()
        } else {
          unlisten = stop
        }
      }).catch(() => {
        if (!disposed) {
          setProgressUnavailable(true)
        }
      })
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  const applyImportResult = useCallback(async (result: LibraryTransferImportResult, attempt = operationAttempt.current) => {
    for (const record of result.importedAudiobooks) {
      if (!isUserUploadUrl(record.documentUrl)) {
        continue
      }
      upsertUserUpload({
        url: record.documentUrl,
        title: record.title,
        modelId: record.modelId,
        textPreprocessor: record.textPreprocessor,
        voice: record.voice,
        speed: record.speed,
        dtype: record.dtype,
        silmaNfeStep: record.silmaNfeStep,
        chunks: record.chunks,
        audioDurationSec: record.audioDurationSec,
        wavBytes: record.wavBytes,
      })
    }
    try {
      if (result.imported > 0 || result.audiobooksImported > 0) {
        await onImported()
      }
    } catch {
      if (alive.current && operationAttempt.current === attempt) {
        setControlError(t('libraryTransfer.refreshAfterImportFailed'))
      }
    }
    if (alive.current && operationAttempt.current === attempt) {
      setProgress(null)
      setStatus({
        state: 'imported',
        result,
      })
    }
  }, [onImported, t])

  const handleExport = async () => {
    if (busy) {
      return
    }
    setProgress(null)
    setStatus({ state: 'exporting' })
    try {
      const result = await exportLibrary(effectiveDocumentIds, selectedAudiobookIds)
      setStatus(result ? {
        state: 'exported',
        result,
      } : { state: 'idle' })
    } catch (error) {
      setStatus({
        state: 'error',
        message: formatTransferError(error, locale, t),
      })
    }
  }

  const handleImport = async () => {
    if (busy) {
      return
    }
    setProgress(null)
    setStatus({ state: 'importing' })
    try {
      const result = await importLibrary()
      if (!result) {
        setStatus({ state: 'idle' })
        return
      }
      await applyImportResult(result)
    } catch (error) {
      setStatus({
        state: 'error',
        message: formatTransferError(error, locale, t),
      })
    }
  }

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])

  useEffect(() => {
    if (ownershipState !== 'loading') {
      return
    }
    let disposed = false
    void getNetworkTransferStatus().then(next => {
      if (disposed) {
        return
      }
      if (next) {
        if (next.id !== networkSessionId) {
          setMode(next.role === 'sender' ? 'send' : 'receive')
          setFileMode(false)
          setShowConnection(true)
          setConnectionMode(next.mode)
          setSourceAddress('')
          setPairingCode('')
          setPeerName('')
          if (next.role === 'sender') {
            void loadContent()
          }
        }
        setNetworkStatus(next)
      } else {
        setNetworkStatus(previous => previous && isNetworkTransferActive(previous) ? {
          ...previous,
          state: 'outcomeUnknown',
          listenerReady: false,
          addresses: [],
          code: '',
          cancellable: false,
          canRetry: false,
        } : null)
      }
      operationAttempt.current += 1
      pollRevision.current += 1
      setCancelling(false)
      setRetrying(false)
      setStatusUnavailable(false)
      setOwnershipState('ready')
    }).catch(() => {
      if (!disposed) {
        setOwnershipState('failed')
      }
    })
    return () => {
      disposed = true
    }
  }, [ownershipState, networkSessionId, loadContent])

  useEffect(() => {
    if (networkSessionId === undefined || !networkActive || ownershipState !== 'ready') {
      return
    }
    const id = networkSessionId
    let disposed = false
    let pending = false
    const timer = window.setInterval(() => {
      if (pending) {
        return
      }
      pending = true
      const revision = pollRevision.current
      void getNetworkTransferStatus(id).then(next => {
        if (disposed || revision !== pollRevision.current) {
          return
        }
        if (!next) {
          setStatusUnavailable(true)
          setOwnershipState('loading')
          return
        }
        if (next.id !== id) {
          setStatusUnavailable(true)
          return
        }
        setNetworkStatus(next)
        if (next.state === 'cancelled') {
          setSourceAddress('')
          setPairingCode('')
          setPeerName('')
        }
        setStatusUnavailable(false)
        if (!isNetworkTransferActive(next)) {
          operationAttempt.current += 1
          pollRevision.current += 1
          setRetrying(false)
        }
        if (!isNetworkTransferActive(next) || !next.cancellable) {
          setCancelling(false)
        }
      }).catch(() => {
        if (!disposed && revision === pollRevision.current) {
          setStatusUnavailable(true)
        }
      })
        .finally(() => {
          pending = false
        })
    }, 500)
    return () => {
      disposed = true
      window.clearInterval(timer)
    }
  }, [networkSessionId, networkActive, ownershipState])

  useEffect(() => {
    if (networkStatus?.state !== 'complete' || networkStatus.role !== 'receiver'
      || !networkStatus.result || appliedResult.current === networkStatus.id) {
      return
    }
    appliedResult.current = networkStatus.id
    const attempt = operationAttempt.current
    void applyImportResult(networkStatus.result).catch(error => {
      if (alive.current && operationAttempt.current === attempt) {
        setControlError(formatTransferError(error, locale, t))
        setStatus({
          state: 'imported',
          result: networkStatus.result!,
        })
      }
    })
  }, [networkStatus, applyImportResult, locale, t])

  const handleStartNetwork = async () => {
    if (busy || !mode || fileMode || !showConnection || !validConnection || (mode === 'send' && (!sendSelectionReady || !hasContent))) {
      return
    }
    const attempt = ++operationAttempt.current
    setProgress(null)
    setNetworkStatus(null)
    setCancelling(false)
    setControlError(null)
    setStatusUnavailable(false)
    setStarting(true)
    setStatus({ state: 'idle' })
    try {
      const next = await startNetworkTransfer({
        role: mode === 'send' ? 'sender' : 'receiver',
        mode: connectionMode,
        interfaceId: networkId,
        ...(listening ? { port: Number(port) } : {
          address: sourceAddress.trim(),
          code: pairingCode,
        }),
        ...(mode === 'send' ? {
          selection: {
            documentIds: effectiveDocumentIds,
            audiobookIds: selectedAudiobookIds,
          },
        } : {}),
      })
      if (alive.current && operationAttempt.current === attempt) {
        setNetworkStatus(next)
      }
    } catch (error) {
      if (alive.current && operationAttempt.current === attempt) {
        setStatus({
          state: 'error',
          message: formatTransferError(error, locale, t),
        })
      }
    } finally {
      if (alive.current && operationAttempt.current === attempt) {
        setStarting(false)
      }
    }
  }

  const handleCancelNetwork = async () => {
    if (!networkStatus || cancelling) {
      return
    }
    if (!networkActive) {
      if (await resetNetwork()) {
        setShowConnection(true)
      }
      return
    }
    const id = networkStatus.id
    const attempt = operationAttempt.current
    setCancelling(true)
    setControlError(null)
    try {
      const cancelled = await cancelNetworkTransfer(id)
      if (!cancelled && alive.current && operationAttempt.current === attempt) {
        setCancelling(false)
      }
    } catch (error) {
      if (alive.current && operationAttempt.current === attempt) {
        setCancelling(false)
        setControlError(formatTransferError(error, locale, t))
      }
    }
  }

  const handleRetryNetwork = async () => {
    if (!networkStatus?.canRetry || retrying || cancelling) {
      return
    }
    setRetrying(true)
    setControlError(null)
    const id = networkStatus.id
    const attempt = operationAttempt.current
    try {
      await retryNetworkTransfer(id)
      if (alive.current && operationAttempt.current === attempt) {
        pollRevision.current += 1
        setRetrying(false)
        setNetworkStatus(current => current?.id === id && isNetworkTransferActive(current) ? {
          ...current,
          canRetry: false,
        } : current)
      }
    } catch (error) {
      if (alive.current && operationAttempt.current === attempt) {
        setControlError(formatTransferError(error, locale, t))
      }
    } finally {
      if (alive.current && operationAttempt.current === attempt) {
        setRetrying(false)
      }
    }
  }

  const resetNetwork = async () => {
    if (networkActive || dismissing) {
      return false
    }
    const previous = networkStatus
    operationAttempt.current += 1
    const attempt = operationAttempt.current
    setDismissing(true)
    setControlError(null)
    try {
      if (previous) {
        await dismissNetworkTransfer(previous.id)
      }
      if (!alive.current || operationAttempt.current !== attempt) {
        return false
      }
      setNetworkStatus(null)
      setCancelling(false)
      setRetrying(false)
      setStatusUnavailable(false)
      setSourceAddress('')
      setPairingCode('')
      setPeerName('')
      setStatus({ state: 'idle' })
      setProgress(null)
      return true
    } catch (error) {
      if (alive.current && operationAttempt.current === attempt) {
        setControlError(formatTransferError(error, locale, t))
      }
      return false
    } finally {
      if (alive.current && operationAttempt.current === attempt) {
        setDismissing(false)
      }
    }
  }
  const selectMode = async (nextMode: TransferMode | null, nextFile = false) => {
    if (busy || !await resetNetwork()) {
      return
    }
    setMode(nextMode)
    setFileMode(nextFile)
    setShowConnection(nextMode === 'receive' && !nextFile)
    setConnectionMode('push')
    if (nextMode === 'send' && mode !== 'send') {
      void loadContent()
    }
    if (!nextMode) {
      setSelectedDocumentIds([])
      setSelectedAudiobookIds([])
      setDocumentFilter('')
      setShowSelectedDocuments(false)
    }
  }
  const goBack = async () => {
    if (!mode || ownershipState === 'failed') {
      await leave(onBack)
      return
    }
    if (mode === 'send' && showConnection && !completed) {
      if (!busy && await resetNetwork()) {
        setShowConnection(false)
      }
    } else {
      await selectMode(null)
    }
  }
  const selectConnectionMode = async (next: TransferConnectionMode) => {
    if (busy) {
      return
    }
    if (!await resetNetwork()) {
      return
    }
    setConnectionMode(next)
  }
  const leave = async (navigate: () => void) => {
    if (await resetNetwork()) {
      navigate()
    }
  }

  const focusPairingCode = useCallback((element: HTMLInputElement | null) => {
    element?.focus()
  }, [])
  const handlePeerSelectionPending = useCallback((pending: boolean) => {
    setSelectingPeer(pending)
    if (pending) {
      setSourceAddress('')
      setPairingCode('')
      setPeerName('')
    }
  }, [])

  const selectionSummary = t('libraryTransfer.selectionSummary', {
    documents: effectiveDocumentIds.length,
    audiobooks: selectedAudiobookIds.length,
  })
  const connectionHelp = !networkId
    ? t(networksLoading ? 'libraryTransfer.loadingNetworks' : networkError ? 'libraryTransfer.networkUnavailable' : 'libraryTransfer.chooseNetwork')
    : selectingPeer ? t('libraryTransfer.checkingDevice')
      : listening
        ? !validPort ? t('libraryTransfer.invalidPort') : null
        : !sourceAddress.trim() ? t('libraryTransfer.receiveNeedsPeer')
          : !validConnection ? t('libraryTransfer.codeRequired') : null
  const switchToFile = mode && <button type="button" className="app-dialog-cancel" disabled={busy} onClick={() => {
    void selectMode(mode, true)
  }}>
    {mode === 'send' ? <ExportIcon /> : <ImportIcon />}
    {t(mode === 'send' ? 'libraryTransfer.saveInstead' : 'libraryTransfer.importInstead')}
  </button>

  return (
    <AppDialog
      className={mode ? 'library-transfer-dialog library-transfer-dialog-task' : 'library-transfer-dialog'}
      title={t(!mode ? 'libraryTransfer.title' : fileMode
        ? mode === 'send' ? 'libraryTransfer.exportTitle' : 'libraryTransfer.importTitle'
        : mode === 'send' ? 'libraryTransfer.modeSend' : 'libraryTransfer.modeReceive')}
      description={!mode ? t('libraryTransfer.description') : undefined}
      showCloseButton
      fallbackFocusRef={fallbackFocusRef}
      navigationDisabled={busy && (ownershipState !== 'failed' || networkActive)}
      onBack={() => {
        void goBack()
      }}
      onCancel={() => {
        void leave(onClose)
      }}
    >
      {!mode && <div className="library-transfer-primary-section library-transfer-home">
        <h3 ref={stepHeading} tabIndex={-1}>{t('libraryTransfer.nearbyTitle')}</h3>
        <p>{t('libraryTransfer.nearbyMethodHelp')}</p>
        <button type="button" className="app-dialog-cancel library-transfer-destination" onClick={() => void selectMode('send')} disabled={busy}>
          <SendIcon />
          <span>{t('libraryTransfer.modeSend')}</span>
          <ChevronIcon direction="end" />
        </button>
        <button type="button" className="app-dialog-cancel library-transfer-destination" onClick={() => void selectMode('receive')} disabled={busy}>
          <ReceiveIcon />
          <span>{t('libraryTransfer.modeReceive')}</span>
          <ChevronIcon direction="end" />
        </button>
        <h3>{t('libraryTransfer.fileMethod')}</h3>
        <p>{t('libraryTransfer.fileMethodHelp')}</p>
        <button type="button" className="app-dialog-cancel library-transfer-destination" onClick={() => void selectMode('send', true)} disabled={busy}>
          <ExportIcon />
          <span>{t('libraryTransfer.exportTitle')}</span>
          <ChevronIcon direction="end" />
        </button>
        <button type="button" className="app-dialog-cancel library-transfer-destination" onClick={() => void selectMode('receive', true)} disabled={busy}>
          <ImportIcon />
          <span>{t('libraryTransfer.importTitle')}</span>
          <ChevronIcon direction="end" />
        </button>
      </div>}

      {ownershipState === 'loading' && <p role="status" aria-live="polite">{t('libraryTransfer.diagnostics.loading')}</p>}
      {ownershipState === 'failed' && <div className="library-transfer-primary-section" role="alert">
        <p className="app-dialog-error">{t('libraryTransfer.statusUnavailable')}</p>
        <button type="button" className="app-dialog-cancel" onClick={() => setOwnershipState('loading')}><RetryIcon />{t('common.retry')}</button>
      </div>}

      {mode && !fileMode && showConnection && !networkFlowVisible && !completed && <section className="library-transfer-primary-section library-transfer-network">
        <header>
          {mode === 'send' && <small id={stepId} className="library-transfer-step">{t('libraryTransfer.stepOf', {
            step: 2,
            total: 2,
          })}</small>}
          <h3 ref={stepHeading} tabIndex={-1} aria-describedby={mode === 'send' ? stepId : undefined}>{t('libraryTransfer.pairDevices')}</h3>
        </header>
        {mode === 'send' && <div className="library-transfer-selection-summary">
          <p>{selectionSummary}</p>
          <button type="button" disabled={busy} onClick={() => void goBack()}>{t('libraryTransfer.changeSelection')}</button>
        </div>}
        <div className="library-transfer-mode" role="group" aria-label={t('libraryTransfer.pairDevices')}>
          <button type="button" aria-pressed={listening} disabled={busy} onClick={() => {
            if (!listening) {
              void selectConnectionMode(mode === 'receive' ? 'push' : 'pull')
            }
          }}>{t('libraryTransfer.showCodeHere')}</button>
          <button type="button" aria-pressed={!listening} disabled={busy} onClick={() => {
            if (listening) {
              void selectConnectionMode(mode === 'receive' ? 'pull' : 'push')
            }
          }}>{t('libraryTransfer.enterTheirCode')}</button>
        </div>
        {(listening || !sourceAddress.trim()) && <p>{t(mode === 'send'
          ? listening ? 'libraryTransfer.senderListensDescription' : 'libraryTransfer.sendDescription'
          : listening ? 'libraryTransfer.receiveDescription' : 'libraryTransfer.receiverConnectsDescription')}</p>}
        {!listening && networkId && <>
          {!sourceAddress.trim() && <NearbySessions key={`${networkId}:${connectionMode}`} interfaceId={networkId} mode={connectionMode} disabled={busy}
            onSelectionPending={handlePeerSelectionPending}
            onSelect={(address, name) => {
              setSourceAddress(address)
              setPeerName(name)
              setPairingCode('')
            }} />}
          {peerName ? <div className="library-transfer-selection-summary">
            <p role="status">{t('libraryTransfer.selectedPeer')}: <bdi>{peerName}</bdi></p>
            <button type="button" disabled={busy} onClick={() => {
              setSourceAddress('')
              setPeerName('')
              setPairingCode('')
              stepHeading.current?.focus()
            }}>{t('libraryTransfer.chooseAnotherDevice')}</button>
          </div> : <details className="library-transfer-alternate">
            <summary>{t('libraryTransfer.manualAddress')}</summary>
            <label className="library-transfer-pairing-fields"><span>{t('libraryTransfer.peerAddress')}</span>
              <input type="text" dir="ltr" value={sourceAddress} disabled={busy || selectingPeer} placeholder="192.168.1.20:53318"
                onChange={event => {
                  setSourceAddress(event.target.value)
                  setPeerName('')
                  setPairingCode('')
                }} />
            </label>
          </details>}
          {sourceAddress.trim() && <label className="library-transfer-pairing-fields"><span>{t('libraryTransfer.pairingCode')}</span>
            <input type="text" dir="ltr" ref={peerName ? focusPairingCode : undefined} value={pairingCode} disabled={busy || selectingPeer} autoCapitalize="characters" autoCorrect="off" spellCheck={false}
              placeholder="ABCD-EFGH-JKLM" aria-invalid={pairingCode.length === 14 && !validCode} aria-describedby={connectionHelp ? connectionHelpId : undefined} onChange={event => setPairingCode(formatPairingCode(event.target.value))} />
          </label>}
        </>}
        {connectionHelp && <p id={connectionHelpId} role="status">{connectionHelp}</p>}
        {mode === 'send' && selectionEmpty && <p id={selectionHelpId} role="status">{t('libraryTransfer.selectAtLeastOne')}</p>}
        {networkId && (listening || sourceAddress.trim()) && <button type="button" className="app-dialog-submit library-transfer-primary"
          disabled={busy || !validConnection || (mode === 'send' && (!sendSelectionReady || !hasContent))}
          aria-describedby={[connectionHelp ? connectionHelpId : '', mode === 'send' && selectionEmpty ? selectionHelpId : ''].filter(Boolean).join(' ') || undefined}
          onClick={() => void handleStartNetwork()}>
          {listening ? <PairingCodeIcon /> : mode === 'send' ? <SendIcon /> : <ReceiveIcon />}
          {t(listening ? 'libraryTransfer.showPairingDetails' : mode === 'send' ? 'libraryTransfer.startSending' : 'libraryTransfer.receive')}
        </button>}
        <TransferStatusMessage status={status} />
        {switchToFile}
        <details ref={networkSettings} className="library-transfer-alternate">
          <summary>{t('libraryTransfer.networkSettings')}</summary>
          {networkId && !networkError && <p>{t('libraryTransfer.network')}: <bdi>{networks.find(network => network.id === networkId)?.name}</bdi></p>}
          <div className="library-transfer-alternate-content">
            <div className="library-transfer-network-row">
              <AppSelect
                ariaLabel={t('libraryTransfer.network')}
                value={networkId}
                options={[{
                  value: '',
                  label: t('libraryTransfer.chooseNetwork'),
                  disabled: true,
                }, ...networks.map(network => ({
                  value: network.id,
                  label: `${network.name} · ${network.addresses.join(', ')}`,
                }))]}
                disabled={busy || !networks.length}
                onChange={id => {
                  setNetworkId(id)
                  setSourceAddress('')
                  setPairingCode('')
                  setPeerName('')
                }}
              />
              <button type="button" className="app-dialog-cancel" aria-label={t('libraryTransfer.refreshNetworks')} title={t('libraryTransfer.refreshNetworks')}
                aria-busy={networksLoading || undefined} disabled={busy || networksLoading} onClick={() => {
                  void loadNetworks()
                }}>
                {networksLoading
                  ? <span className="spinner" aria-hidden="true" />
                  : <RetryIcon />}
              </button>
            </div>
            {networkError && <p role="alert">{t('libraryTransfer.networkUnavailable')}</p>}
            {listening && <label className="library-transfer-pairing-fields library-transfer-port">
              <span>{t('libraryTransfer.port')}</span>
              <input type="number" min="1024" max="65535" value={port} disabled={busy} aria-invalid={!validPort} aria-describedby={portHelpId}
                onChange={event => setPort(event.target.value)} />
              <small id={portHelpId} dir="ltr">1024–65535</small>
            </label>}
          </div>
        </details>
      </section>}
      {statusUnavailable && busy && <p role="alert" className="app-dialog-error">{t('libraryTransfer.statusUnavailable')}</p>}
      {mode && <div className="library-transfer-actions">
        {status.state === 'imported' ? <LibraryTransferCompletion headingRef={stepHeading} kind="receive" result={status.result} />
          : networkStatus?.state === 'complete' && networkStatus.role === 'sender'
            ? <LibraryTransferCompletion headingRef={stepHeading} kind="send" status={networkStatus} />
            : networkStatus?.state === 'complete' && networkStatus.result
              ? <LibraryTransferCompletion headingRef={stepHeading} kind="receive" result={networkStatus.result} />
              : networkFlowVisible ? <><LibraryNetworkFlow headingRef={stepHeading} role={mode === 'send' ? 'sender' : 'receiver'} starting={starting} status={statusUnavailable && networkStatus ? {
                ...networkStatus,
                listenerReady: false,
                canRetry: false,
              } : networkStatus} locale={locale} cancelling={cancelling} dismissing={dismissing} retrying={retrying}
              onExit={() => {
                void handleCancelNetwork()
              }} onRetry={() => {
                void handleRetryNetwork()
              }} />
              {!networkActive && !starting && <section className="library-transfer-primary-section">{switchToFile}</section>}
              {networkActive && (networkStatus?.state === 'waitingResume' || networkStatus?.state === 'waiting') && <p>{t('libraryTransfer.cancelToUseFile')}</p>}
              </>
                : mode === 'send' && !showConnection ? (
                  <section className="library-transfer-primary-section">
                    <header>
                      {!fileMode && <small id={stepId} className="library-transfer-step">{t('libraryTransfer.stepOf', {
                        step: 1,
                        total: 2,
                      })}</small>}
                      <h3 ref={stepHeading} tabIndex={-1} aria-describedby={!fileMode ? stepId : undefined}>{t('libraryTransfer.chooseContent')}</h3>
                    </header>
                    {!documentsLoaded && (
                      <div className="library-transfer-status library-transfer-status-busy" role="status" aria-live="polite">
                        <span className="spinner" aria-hidden="true" />
                        <span>{t('libraryTransfer.loadingDocuments')}</span>
                      </div>
                    )}
                    {documentsLoadFailed && (
                      <>
                        <p className="app-dialog-error" role="alert">
                          {t('libraryTransfer.documentsLoadFailed')}
                        </p>
                        <button type="button" className="app-dialog-cancel" onClick={() => {
                          void loadContent()
                        }}>
                          <RetryIcon />{t('common.retry')}
                        </button>
                      </>
                    )}
                    {documents.length > 0 && (
                      <details className="library-transfer-content" open>
                        <summary>
                          <ChevronIcon direction="end" />
                          <span>
                            <strong aria-live="polite">
                              {t('libraryTransfer.includeDocuments', {
                                selected: effectiveDocumentIds.length,
                                count: documents.length,
                              })}
                            </strong>
                            <small>{t('libraryTransfer.includeDocumentsDescription')}</small>
                          </span>
                        </summary>
                        <div className="library-transfer-picker">
                          {documents.length >= DOCUMENT_FILTER_THRESHOLD && (
                            <>
                              <label className="library-transfer-filter">
                                <span>{t('libraryTransfer.filterDocuments')}</span>
                                <input
                                  type="search"
                                  value={documentFilter}
                                  disabled={busy}
                                  onChange={(event) => setDocumentFilter(event.target.value)}
                                />
                              </label>
                              <div className="library-transfer-filter-state">
                                <span role="status" aria-live="polite">
                                  {t('libraryTransfer.showingDocuments', {
                                    shown: filteredDocuments.length,
                                    count: documents.length,
                                  })}
                                </span>
                                <label>
                                  <input
                                    type="checkbox"
                                    checked={showSelectedDocuments}
                                    disabled={busy}
                                    onChange={(event) => setShowSelectedDocuments(event.target.checked)}
                                  />
                                  <span>{t('libraryTransfer.showSelectedDocuments')}</span>
                                </label>
                              </div>
                            </>
                          )}
                          <div className="library-transfer-picker-actions">
                            {!showSelectedDocuments && (
                              <button
                                type="button"
                                className="app-dialog-cancel"
                                disabled={busy || allScopedDocumentsSelected || scopedDocumentIds.length === 0}
                                onClick={() => setSelectedDocumentIds((current) => (
                                  updateScopedSelection(current, scopedDocumentIds, true)
                                ))}
                              >
                                {t(documentFilterActive
                                  ? 'libraryTransfer.selectMatchingDocuments'
                                  : 'common.selectAll')}
                              </button>
                            )}
                            <button
                              type="button"
                              className="app-dialog-cancel"
                              disabled={busy || !anyScopedDocumentsSelected}
                              onClick={() => setSelectedDocumentIds((current) => (
                                updateScopedSelection(current, scopedDocumentIds, false)
                              ))}
                            >
                              {t(showSelectedDocuments
                                ? 'libraryTransfer.deselectShownDocuments'
                                : documentFilterActive
                                  ? 'libraryTransfer.deselectMatchingDocuments'
                                  : 'common.deselectAll')}
                            </button>
                          </div>
                          <div className="library-transfer-picker-list">
                            {filteredDocuments.map((document) => {
                              const required = requiredDocumentIds.has(document.id)
                              return (
                                <label key={document.id}>
                                  <input
                                    type="checkbox"
                                    checked={required || selectedDocumentIds.includes(document.id)}
                                    disabled={busy || required}
                                    onChange={(event) => {
                                      setSelectedDocumentIds((current) => event.target.checked
                                        ? [...current, document.id]
                                        : current.filter((id) => id !== document.id))
                                    }}
                                  />
                                  <span>
                                    <strong><bdi>{document.title}</bdi></strong>
                                    <small className="library-transfer-item-meta">
                                      <span dir="ltr">{document.format.toUpperCase()}</span>
                                      {required && <span>{t('libraryTransfer.requiredByAudiobook')}</span>}
                                    </small>
                                  </span>
                                </label>
                              )
                            })}
                            {filteredDocuments.length === 0 && (
                              <p className="library-transfer-empty">
                                {t(showSelectedDocuments
                                  ? 'libraryTransfer.noSelectedDocuments'
                                  : 'libraryTransfer.noMatchingDocuments')}
                              </p>
                            )}
                          </div>
                        </div>
                      </details>
                    )}
                    {sendSelectionReady && audiobooksState === 'loading' && <p role="status">{t('libraryTransfer.loadingAudiobooks')}</p>}
                    {sendSelectionReady && audiobooksState === 'failed' && <>
                      <p role="alert">{t('libraryTransfer.audiobooksLoadFailed')}</p>
                      <button type="button" className="app-dialog-cancel" disabled={busy} onClick={() => void loadAudiobooks()}><RetryIcon />{t('common.retry')}</button>
                    </>}
                    {sendSelectionReady && savedAudiobooks.length > 0 && (
                      <details className="library-transfer-content">
                        <summary>
                          <ChevronIcon direction="end" />
                          <span>
                            <strong aria-live="polite">
                              {t('libraryTransfer.includeAudiobooks', {
                                selected: selectedAudiobookIds.length,
                                count: savedAudiobooks.length,
                              })}
                            </strong>
                            <small>{t('libraryTransfer.includeAudiobooksDescription')}</small>
                          </span>
                        </summary>
                        <div className="library-transfer-picker">
                          <div className="library-transfer-picker-actions">
                            <button
                              type="button"
                              className="app-dialog-cancel"
                              disabled={busy || selectedAudiobookIds.length === savedAudiobooks.length}
                              onClick={() => setSelectedAudiobookIds(savedAudiobooks.map((record) => record.id))}
                            >
                              {t('common.selectAll')}
                            </button>
                            <button
                              type="button"
                              className="app-dialog-cancel"
                              disabled={busy || selectedAudiobookIds.length === 0}
                              onClick={() => setSelectedAudiobookIds([])}
                            >
                              {t('common.deselectAll')}
                            </button>
                          </div>
                          <div className="library-transfer-picker-list">
                            {savedAudiobooks.map((record) => {
                              const meta = formatSavedAudiobookMetaParts(
                                technicalT,
                                record.modelId,
                                record.voice,
                                record.speed,
                                record.textPreprocessor,
                                record.audioDurationSec,
                                record.wavBytes,
                              )
                              return (
                                <label key={record.id}>
                                  <input
                                    type="checkbox"
                                    checked={selectedAudiobookIds.includes(record.id)}
                                    disabled={busy}
                                    onChange={(event) => {
                                      setSelectedAudiobookIds((current) => event.target.checked
                                        ? [...current, record.id]
                                        : current.filter((id) => id !== record.id))
                                    }}
                                  />
                                  <span>
                                    <strong><bdi>{record.title}</bdi></strong>
                                    <small className="library-transfer-item-meta" dir="ltr">
                                      {meta.map((part) => <span key={part}>{part}</span>)}
                                    </small>
                                  </span>
                                </label>
                              )
                            })}
                          </div>
                        </div>
                      </details>
                    )}
                    {selectionEmpty && (
                      <p id={selectionHelpId} role="status">{t(documents.length || savedAudiobooks.length || audiobooksState === 'failed' ? 'libraryTransfer.selectAtLeastOne' : 'libraryTransfer.emptyLibrary')}</p>
                    )}
                    <p className="library-transfer-selection-summary" role="status">{selectionSummary}</p>
                    {fileMode ? <>
                      <p>{t('libraryTransfer.exportDescription')}</p>
                      <p id={exportPrivacyId} className="library-transfer-privacy-note">{t('libraryTransfer.exportPrivacy')}</p>
                      <button type="button" className="app-dialog-submit library-transfer-primary"
                        disabled={busy || !sendSelectionReady || !hasContent}
                        aria-busy={status.state === 'exporting' || undefined}
                        aria-describedby={selectionEmpty ? `${selectionHelpId} ${exportPrivacyId}` : exportPrivacyId}
                        onClick={() => void handleExport()}>
                        {t(status.state === 'exporting' ? 'libraryTransfer.exporting' : 'libraryTransfer.export')}
                      </button>
                      {status.state === 'exporting' && <TransferPreparationMessage />}
                      <TransferStatusMessage status={status} />
                      <button type="button" className="app-dialog-cancel" disabled={busy} onClick={() => void selectMode('send')}><SearchIcon />{t('libraryTransfer.nearbyInstead')}</button>
                    </> : <>
                      <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy || !sendSelectionReady || !hasContent}
                        aria-describedby={selectionEmpty ? selectionHelpId : undefined}
                        onClick={() => {
                          setStatus({ state: 'idle' })
                          setProgress(null)
                          setShowConnection(true)
                        }}>
                        {t('libraryTransfer.continueToConnection')}
                      </button>
                      {switchToFile}
                    </>}
                  </section>
                ) : fileMode ? (
                  <section className="library-transfer-primary-section">
                    <header><h3 ref={stepHeading} tabIndex={-1}>{t('libraryTransfer.importTitle')}</h3></header>
                    <p>{t('libraryTransfer.importDescription')}</p>
                    <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy} onClick={() => void handleImport()}>
                      <ImportIcon />{t(status.state === 'importing' ? 'libraryTransfer.importing' : 'libraryTransfer.import')}
                    </button>
                    {status.state === 'importing' && (progress?.operation === 'import'
                      ? <TransferProgressMessage progress={progress} locale={locale} />
                      : <div role="status">{t('libraryTransfer.importing')}</div>)}
                    <TransferStatusMessage status={status} />
                    <button type="button" className="app-dialog-cancel" disabled={busy} onClick={() => void selectMode('receive')}><SearchIcon />{t('libraryTransfer.nearbyInstead')}</button>
                  </section>
                ) : null}
        {(completed || status.state === 'exported') && <section className="library-transfer-primary-section">
          <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy} onClick={() => void selectMode(null)}>{t('common.done')}</button>
        </section>}
      </div>}

      {controlError && <p role="alert" className="app-dialog-error">{controlError}</p>}
      {progressUnavailable && <p role="alert">{t('libraryTransfer.diagnostics.progressUnavailable')}</p>}
      {mode && (showConnection || status.state !== 'idle') && <TransferDiagnostics active={busy} revision={`${status.state}:${networkStatus?.state ?? ''}`} />}
    </AppDialog>
  )
}

function TransferProgressMessage({ progress, locale }: { progress: LibraryTransferProgress;
  locale: string }) {
  const { t } = useTranslation()
  const bytesKnown = progress.bytesProcessed !== undefined && progress.bytesTotal !== undefined
  const itemsKnown = progress.itemsProcessed !== undefined && progress.itemsTotal !== undefined
  const value = bytesKnown ? progress.bytesProcessed : itemsKnown ? progress.itemsProcessed : undefined
  const max = bytesKnown ? progress.bytesTotal : itemsKnown ? progress.itemsTotal : undefined
  const message = progress.phase === 'connecting'
    ? t('libraryTransfer.progressConnecting')
    : progress.phase === 'receiving' && bytesKnown
      ? t('libraryTransfer.progressReceiving', {
        processed: formatBytes(progress.bytesProcessed!, locale),
        total: formatBytes(progress.bytesTotal!, locale),
      })
      : progress.phase === 'verifying'
        ? t('libraryTransfer.progressVerifying')
        : progress.phase === 'importingDocuments' && itemsKnown
          ? t('libraryTransfer.progressImportingDocuments', {
            processed: progress.itemsProcessed,
            total: progress.itemsTotal,
          })
          : progress.phase === 'restoringAudiobooks' && itemsKnown
            ? t('libraryTransfer.progressRestoringAudiobooks', {
              processed: progress.itemsProcessed,
              total: progress.itemsTotal,
            })
            : t('libraryTransfer.importing')

  return (
    <div className="library-transfer-progress" role="status" aria-live="polite">
      <span>{message}</span>
      <progress aria-label={message} value={value} max={max} />
      {progress.item && <small dir="auto"><bdi>{progress.item}</bdi></small>}
    </div>
  )
}

export function LibraryNetworkFlow({ role, starting, status, locale, onExit, onRetry, cancelling = false, dismissing = false, retrying = false, headingRef }: {
  role: 'sender' | 'receiver';
  starting: boolean;
  status: LibraryTransferNetworkStatus | null;
  locale: string;
  onExit: () => void;
  onRetry: () => void;
  cancelling?: boolean;
  dismissing?: boolean;
  retrying?: boolean;
  headingRef?: Ref<HTMLHeadingElement>
}) {
  const { t } = useTranslation()
  const active = isNetworkTransferActive(status)
  return <section className="library-transfer-primary-section library-transfer-guided">
    <header><h3 ref={headingRef} tabIndex={-1}>{t(role === 'receiver' ? 'libraryTransfer.receiveTitle' : 'libraryTransfer.sendTitle')}</h3></header>
    {starting || status?.state === 'preparing' || status?.state === 'binding' ? <TransferPreparationMessage receiving={role === 'receiver'} />
      : <LibraryNetworkStatusMessage status={status} locale={locale} />}
    {status?.canRetry && <button type="button" className="app-dialog-cancel" disabled={cancelling || dismissing || retrying} onClick={onRetry}><RetryIcon />{t('common.retry')}</button>}
    <button type="button" disabled={starting || cancelling || dismissing || (active && !status?.cancellable)} onClick={onExit}
      className={active ? 'app-dialog-submit-danger' : 'app-dialog-cancel'}>
      {active || starting ? <CloseIcon /> : <RetryIcon />}
      {t(cancelling ? 'libraryTransfer.cancelling' : (active || starting) ? 'libraryTransfer.cancelTransfer' : 'libraryTransfer.tryPairingAgain')}
    </button>
  </section>
}

export function TransferPreparationMessage({ receiving = false }: { receiving?: boolean }) {
  const { t } = useTranslation()
  return (
    <div className="library-transfer-status library-transfer-status-busy" role="status" aria-live="polite">
      <span className="spinner" aria-hidden="true" />
      <span>{t(receiving ? 'libraryTransfer.exporting' : 'libraryTransfer.preparingSelection')}</span>
    </div>
  )
}

function TransferStatusMessage({ status }: { status: TransferStatus }) {
  const { t } = useTranslation()
  if (
    status.state === 'idle'
    || status.state === 'exporting'
    || status.state === 'importing'
    || status.state === 'imported'
  ) {
    return null
  }
  if (status.state === 'error') {
    return <p className="app-dialog-error" role="alert" dir="auto">{status.message}</p>
  }
  if (status.state === 'exported') {
    return (
      <div className="library-transfer-status" role="status" aria-live="polite">
        <span>{t('libraryTransfer.exportComplete', { count: status.result.documents })}</span>
        {status.result.audiobooks > 0 && (
          <span>{t('libraryTransfer.audiobooksExported', { count: status.result.audiobooks })}</span>
        )}
      </div>
    )
  }

  return null
}

type LibraryTransferCompletionProps = { headingRef?: Ref<HTMLHeadingElement> } & (
  | { kind: 'send';
    status: LibraryTransferNetworkStatus }
  | { kind: 'receive';
    result: LibraryTransferImportResult })

export function LibraryTransferCompletion({ headingRef, ...props }: LibraryTransferCompletionProps) {
  const { t } = useTranslation()
  const result = props.kind === 'receive' ? props.result : null
  const hasFailures = Boolean(result && (result.failed > 0 || result.audiobooksFailed > 0))

  return (
    <section
      className={`library-transfer-completion${hasFailures ? ' library-transfer-completion-issues' : ''}`}
      role="status"
      aria-live="polite"
    >
      <span className="library-transfer-completion-icon" aria-hidden="true">
        {hasFailures ? '!' : '✓'}
      </span>
      <h3 ref={headingRef} tabIndex={-1}>{t(hasFailures
        ? 'libraryTransfer.completionPartialTitle'
        : 'libraryTransfer.completionTitle')}</h3>
      {props.kind === 'send' ? (
        <>
          {/* The sender receives package counts, not the target's per-item import result. */}
          <p>{t('libraryTransfer.sendComplete')}</p>
          <div className="library-transfer-result">
            <span>{t('libraryTransfer.documentsSent', { count: props.status.documents })}</span>
            {props.status.audiobooks > 0 && (
              <span>{t('libraryTransfer.audiobooksSent', { count: props.status.audiobooks })}</span>
            )}
          </div>
        </>
      ) : (
        <div className="library-transfer-result">
          <span>{t('libraryTransfer.importComplete', {
            imported: props.result.imported,
            skipped: props.result.skipped,
            failed: props.result.failed,
          })}</span>
          {props.result.audiobooksSelected > 0 && (
            <span>{t('libraryTransfer.audiobooksImportComplete', {
              imported: props.result.audiobooksImported,
              skipped: props.result.audiobooksSkipped,
              failed: props.result.audiobooksFailed,
            })}</span>
          )}
          {props.result.failures.length > 0 && (
            <details>
              <summary>{t('libraryTransfer.failureDetails')}</summary>
              <ul>
                {props.result.failures.map((failure, index) => (
                  <li key={`${failure.item}-${index}`}>
                    <bdi>{failure.item}</bdi>: <span dir="auto">{failure.error}</span>
                  </li>
                ))}
              </ul>
            </details>
          )}
        </div>
      )}
    </section>
  )
}

function LibraryNetworkStatusMessage({ status, locale }: { status: LibraryTransferNetworkStatus | null;
  locale: string }) {
  const { t } = useTranslation()
  if (!status || status.state === 'cancelled') {
    return null
  }
  if (status.state === 'outcomeUnknown') {
    return <p className="library-transfer-outcome-warning" role="alert">{t('libraryTransfer.outcomeUnknown')}</p>
  }
  if (status.state === 'expired') {
    return <p role="alert">{t('libraryTransfer.expired')}</p>
  }
  if (status.state === 'failed') {
    return <p className="app-dialog-error" role="alert" dir="auto">{formatTransferError(status.error, locale, t)}</p>
  }
  const phase = status.state === 'waitingResume' ? 'waitingToResume'
    : status.state === 'waiting' ? 'waitingForReceiver'
      : status.state === 'finishingImport' ? 'finishingImport'
        : status.state === 'awaitingResult' ? 'awaitingResult'
          : status.state === 'verifying' ? 'progressVerifying' : 'progressConnecting'
  const copying = status.state === 'sending' || status.state === 'receiving'
  return <div className="library-transfer-session">
    {status.receiverProgress ? <TransferProgressMessage progress={status.receiverProgress} locale={locale} />
      : <div role="status" aria-live="polite">
        <span>{copying ? t(status.role === 'sender' ? 'libraryTransfer.progressSending' : 'libraryTransfer.progressReceiving', {
          processed: formatBytes(status.bytesTransferred, locale),
          total: formatBytes(status.packageBytes, locale),
        }) : t(`libraryTransfer.${phase}`)}</span>
        {copying && <progress aria-label={t(status.role === 'sender' ? 'libraryTransfer.sending' : 'libraryTransfer.receiving')} value={status.packageBytes > 0 ? status.bytesTransferred : undefined} max={status.packageBytes || undefined} />}
      </div>}
    {status.error && <p className="app-dialog-error" role="alert" dir="auto">{formatTransferError(status.error, locale, t)}</p>}
    {status.listenerReady && <>
      {status.discovery?.state === 'advertising' && status.discovery.name && <p>
        {t('libraryTransfer.nearby.sessionName')}: <strong><bdi>{status.discovery.name}</bdi></strong>
      </p>}
      {status.discovery && status.discovery.state !== 'advertising' && <p role="status">{t(`libraryTransfer.nearby.${status.discovery.state}`)}</p>}
      <div className="library-transfer-code" role="status"><span>{t('libraryTransfer.pairingCode')}</span><code dir="ltr">{status.code}</code></div>
      <p>{t(status.role === 'receiver' ? 'libraryTransfer.receiverPairingStep' : 'libraryTransfer.senderPairingStep')}</p>
      <details><summary>{t('libraryTransfer.peerAddress')}</summary><p>{status.addresses.map(address => <code key={address} dir="ltr">{address}<br /></code>)}</p></details>
    </>}
    {status.listenerReady && status.expiresAtMs && <small>{t('libraryTransfer.expiresAt', { time: new Intl.DateTimeFormat(locale, { timeStyle: 'short' }).format(status.expiresAtMs) })}</small>}
    <small>{t(status.listenerReady ? 'libraryTransfer.keepOpen' : 'libraryTransfer.keepTransferOpen')}</small>
  </div>
}

function formatBytes(bytes: number, locale: string): string {
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${new Intl.NumberFormat(locale, { maximumFractionDigits: unit === 0 ? 0 : 1 }).format(value)} ${units[unit]}`
}

function formatTransferError(error: unknown, locale: string, t: TFunction): string {
  if (
    isLibraryTransferErrorPayload(error)
    && error.code === 'insufficient-space'
    && error.requiredBytes !== undefined
    && error.availableBytes !== undefined
  ) {
    return t('libraryTransfer.insufficientSpace', {
      required: formatBytes(error.requiredBytes, locale),
      available: formatBytes(error.availableBytes, locale),
    })
  }
  if (isLibraryTransferErrorPayload(error) && error.code === 'TRANSFER_PORT_IN_USE') {
    return t('libraryTransfer.portInUse')
  }
  if (isLibraryTransferErrorPayload(error)) {
    return error.message
  }
  return error instanceof Error ? error.message : String(error)
}
