import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
  type RefObject,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import {
  Tab,
  TabList,
  TabPanel,
  Tabs,
} from 'react-aria-components'
import { AppSelect } from '../components/AppSelect/AppSelect'
import { AppDialog } from '../components/AppDialog/AppDialog'
import { ChevronIcon } from '../components/ChevronIcon/ChevronIcon'
import { WarningIcon } from '../components/WarningIcon/WarningIcon'
import {
  CloseIcon,
  DevicesIcon,
  DocumentIcon,
  EditIcon,
  ExportIcon,
  HeadphonesIcon,
  ImportIcon,
  InfoIcon,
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
import {
  formatDuration,
  formatSpeedLabel,
  formatTextPreprocessorLabel,
} from '../tts/utils/format'
import {
  FALLBACK_TTS_MODELS,
  getTtsModel,
  getTtsVoiceName,
} from '../tts/models'
import { TEXT_PREPROCESSOR_NONE } from '../tts/types'
import {
  listUploadedDocuments,
  type UploadedDocument,
} from '../uploads/DocumentUploads'
import {
  TransferPickerList,
  type PickerFilter,
} from './TransferPickerList'
import './LibraryTransferDialog.css'
import { TransferDiagnostics } from './TransferDiagnostics'
import { TransferDisclosure } from './TransferDisclosure'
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
    message: string;
    chooseAnotherLocation?: boolean;
    portInUse?: boolean }

const EMPTY_PICKER_FILTER: PickerFilter = {
  query: '',
  selectedOnly: false,
}
const AUDIOBOOK_SELECTION_CHANGED = 'audiobook-selection-changed'
type ContentCategory = 'documents' | 'audiobooks'

export function LibraryTransferDialog({ onBack, onClose, onImported, fallbackFocusRef }: LibraryTransferDialogProps) {
  const { t, i18n } = useTranslation()
  const [mode, setMode] = useState<TransferMode | null>(null)
  const [showConnection, setShowConnection] = useState(false)
  const [fileMode, setFileMode] = useState(false)
  const [manualConnection, setManualConnection] = useState(false)
  const [selectingPeer, setSelectingPeer] = useState(false)
  const [status, setStatus] = useState<TransferStatus>({ state: 'idle' })
  const [progress, setProgress] = useState<LibraryTransferProgress | null>(null)
  const [progressUnavailable, setProgressUnavailable] = useState(false)
  const [documents, setDocuments] = useState<UploadedDocument[]>([])
  const [documentsLoaded, setDocumentsLoaded] = useState(false)
  const [documentsLoadFailed, setDocumentsLoadFailed] = useState(false)
  const [selectedDocumentIds, setSelectedDocumentIds] = useState<string[]>([])
  const [contentCategory, setContentCategory] = useState<ContentCategory>('documents')
  const [documentFilter, setDocumentFilter] = useState(EMPTY_PICKER_FILTER)
  const [audiobookFilter, setAudiobookFilter] = useState(EMPTY_PICKER_FILTER)
  const [savedAudiobooks, setSavedAudiobooks] = useState<SavedAudiobookRecord[]>([])
  const [audiobooksState, setAudiobooksState] = useState<'loading' | 'ready' | 'failed'>('loading')
  const [selectedAudiobookIds, setSelectedAudiobookIds] = useState<string[]>([])
  const [networkStatus, setNetworkStatus] = useState<LibraryTransferNetworkStatus | null>(null)
  const [ownershipState, setOwnershipState] = useState<'loading' | 'failed' | 'ready'>('loading')
  const [dismissing, setDismissing] = useState(false)
  const [fileRefreshPending, setFileRefreshPending] = useState(false)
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
  const categoryTabs = useRef<HTMLDivElement>(null)
  const manualAddressInput = useRef<HTMLInputElement>(null)
  const validPort = /^\d+$/.test(port) && Number(port) >= 1024 && Number(port) <= 65535
  const showsPairingCode = mode === 'receive' ? connectionMode === 'push' : connectionMode === 'pull'
  const hasNetwork = Boolean(networkId)
  const needsNetworkSelection = !hasNetwork && !networksLoading && !networkError
  const needsPortCorrection = (showsPairingCode && !validPort) || (status.state === 'error' && status.portInUse)
  const networkNeedsAttention = needsNetworkSelection || needsPortCorrection
  const portHelpId = useId()
  const [sourceAddress, setSourceAddress] = useState('')
  const [pairingCode, setPairingCode] = useState('')
  const [peerName, setPeerName] = useState('')
  const validCode = /^[2-9A-HJ-NP-Z]{12}$/.test(pairingCode.replaceAll('-', ''))
  const hasPeerAddress = Boolean(sourceAddress.trim())
  const choosingPeer = !manualConnection && !hasPeerAddress
  const showPeerConnection = hasNetwork && !showsPairingCode
  const showPairingFields = manualConnection || hasPeerAddress
  const showPairingAction = hasNetwork && (showsPairingCode || showPairingFields)
  const needsPairingCode = hasPeerAddress && !validCode
  const validConnection = hasNetwork && !selectingPeer
    && (showsPairingCode ? validPort : hasPeerAddress && validCode)
  const selectionHelpId = useId()
  const exportPrivacyId = useId()
  const connectionHelpId = useId()
  const manualHelpId = useId()
  const stepId = useId()
  const operationBusy = ['exporting', 'importing'].includes(status.state)
  const networkActive = isNetworkTransferActive(networkStatus)
  const networkSessionId = networkStatus?.id
  const networkFlowVisible = starting || Boolean(networkStatus && networkStatus.state !== 'cancelled')
  const receivedNetworkResult = networkStatus?.state === 'complete' && networkStatus.role === 'receiver'
    && Boolean(networkStatus.result)
  const importRefreshPending = fileRefreshPending || (receivedNetworkResult && status.state !== 'imported')
  const busy = operationBusy || starting || networkActive || importRefreshPending || dismissing || ownershipState !== 'ready'
  const completed = status.state === 'imported' || status.state === 'exported' || networkStatus?.state === 'complete'
  const choosingContent = mode === 'send' && !showConnection && !networkFlowVisible && !completed
  const showPairingSetup = Boolean(mode && !fileMode && showConnection && !networkFlowVisible && !completed)
  const outcomeUnknown = networkStatus?.state === 'outcomeUnknown'
  const showPairingAlternatives = !networkActive && !starting && !outcomeUnknown
  const showTransferReport = ownershipState === 'failed' || Boolean(mode && (showConnection || status.state !== 'idle'))
  useLayoutEffect(() => {
    const heading = stepHeading.current
    const body = heading?.closest<HTMLElement>('.app-dialog-body')
    if (body) {
      body.scrollTop = 0
    }
    heading?.focus({ preventScroll: true })
  }, [mode, showConnection, fileMode, networkFlowVisible, completed, connectionMode])
  const locale = i18n.resolvedLanguage ?? i18n.language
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
  const hasContent = effectiveDocumentIds.length > 0 || selectedAudiobookIds.length > 0
  const sendSelectionReady = documentsLoaded && !documentsLoadFailed
  const selectionEmpty = sendSelectionReady && !hasContent && audiobooksState !== 'loading'
  const selectedAudiobooksReady = selectedAudiobookIds.length === 0 || audiobooksState === 'ready'
  const canSendSelection = sendSelectionReady && hasContent && selectedAudiobooksReady
  const canStartPairing = showPairingSetup && !busy && validConnection
    && (mode !== 'send' || canSendSelection)
  const loadAudiobooks = useCallback(async () => {
    const request = ++audiobookRequest.current
    setAudiobooksState('loading')
    try {
      const next = await listNativeSavedAudiobooks()
      if (audiobookRequest.current === request) {
        setSavedAudiobooks(next)
        // Keep the user's choices on refresh. Only discard IDs the store confirms are gone.
        const available = new Set(next.map(book => book.id))
        setSelectedAudiobookIds(selected => selected.filter(id => available.has(id)))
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

  const retryCatalogue = (load: () => Promise<void>) => {
    categoryTabs.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus()
    void load()
  }

  const clearPairingCredentials = useCallback(() => {
    setSourceAddress('')
    setPairingCode('')
    setPeerName('')
  }, [])

  const loadNetworks = useCallback(async () => {
    const request = ++networkRequest.current
    setNetworksLoading(true)
    setNetworkError(false)
    setNetworks([])
    setNetworkId('')
    clearPairingCredentials()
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
  }, [clearPairingCredentials])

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
      const libraryChanged = result.imported > 0 || result.audiobooksImported > 0 || result.foldersCreated > 0
      if (libraryChanged) {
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

  const reviewAudiobookSelection = () => {
    setContentCategory('audiobooks')
    setStatus({
      state: 'error',
      message: t('libraryTransfer.audiobookSelectionChanged'),
    })
    void loadAudiobooks()
  }

  const handleExport = async () => {
    if (busy) {
      return
    }
    setProgress(null)
    setControlError(null)
    setStatus({ state: 'exporting' })
    try {
      const result = await exportLibrary(effectiveDocumentIds, selectedAudiobookIds)
      setStatus(result ? {
        state: 'exported',
        result,
      } : { state: 'idle' })
    } catch (error) {
      const code = isLibraryTransferErrorPayload(error) ? error.code : undefined
      if (code === AUDIOBOOK_SELECTION_CHANGED) {
        reviewAudiobookSelection()
        return
      }
      const chooseAnotherLocation = code === 'export-location'
      setStatus({
        state: 'error',
        message: chooseAnotherLocation
          ? t('libraryTransfer.exportLocationFailed') : t('libraryTransfer.exportFailed'),
        chooseAnotherLocation,
      })
    }
  }

  const handleImport = async () => {
    if (busy) {
      return
    }
    setProgress(null)
    setControlError(null)
    setStatus({ state: 'importing' })
    let result: LibraryTransferImportResult | null
    try {
      result = await importLibrary()
    } catch (error) {
      const code = isLibraryTransferErrorPayload(error) ? error.code : ''
      setStatus({
        state: 'error',
        message: code === 'insufficient-space' ? formatTransferError(error, locale, t)
          : t(code === 'invalid-transfer-file' ? 'libraryTransfer.invalidTransferFile'
            : code === 'unreadable-transfer-file' ? 'libraryTransfer.unreadableTransferFile' : 'libraryTransfer.fileImportFailed'),
      })
      return
    }
    if (!result) {
      // Cancelling the system picker leaves the previous import result or error intact.
      setStatus(status)
      setControlError(controlError)
      return
    }
    setFileRefreshPending(true)
    setStatus({
      state: 'imported',
      result,
    })
    try {
      await applyImportResult(result)
    } catch {
      setControlError(t('libraryTransfer.refreshAfterImportFailed'))
    } finally {
      setFileRefreshPending(false)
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
          setManualConnection(false)
          clearPairingCredentials()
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
  }, [ownershipState, networkSessionId, loadContent, clearPairingCredentials])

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
          setManualConnection(false)
          clearPairingCredentials()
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
  }, [networkSessionId, networkActive, ownershipState, clearPairingCredentials])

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
    if (!mode || !canStartPairing) {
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
        ...(showsPairingCode ? { port: Number(port) } : {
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
          portInUse: isLibraryTransferErrorPayload(error) && error.code === 'TRANSFER_PORT_IN_USE',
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
      const portInUse = networkStatus.error?.code === 'TRANSFER_PORT_IN_USE'
      const selectionChanged = networkStatus.error?.code === AUDIOBOOK_SELECTION_CHANGED
      if (await resetNetwork()) {
        setShowConnection(!selectionChanged)
        if (selectionChanged) {
          reviewAudiobookSelection()
        }
        if (portInUse) {
          setStatus({
            state: 'error',
            message: t('libraryTransfer.portInUse'),
            portInUse: true,
          })
        }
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
      setManualConnection(false)
      clearPairingCredentials()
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
      setContentCategory('documents')
      setDocumentFilter(EMPTY_PICKER_FILTER)
      setAudiobookFilter(EMPTY_PICKER_FILTER)
    }
  }
  const goBack = async () => {
    if (!mode || ownershipState === 'failed') {
      await leave(onBack)
      return
    }
    if (mode === 'send' && showConnection && !completed) {
      const selectionChanged = networkStatus?.error?.code === AUDIOBOOK_SELECTION_CHANGED
      if (!busy && await resetNetwork()) {
        setShowConnection(false)
        if (selectionChanged) {
          reviewAudiobookSelection()
        }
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

  useLayoutEffect(() => {
    if (manualConnection) {
      manualAddressInput.current?.focus()
    }
  }, [manualConnection])
  const focusPairingCode = useCallback((element: HTMLInputElement | null) => {
    element?.focus()
  }, [])
  const handlePeerSelectionPending = useCallback((pending: boolean) => {
    setSelectingPeer(pending)
    if (pending) {
      clearPairingCredentials()
    }
  }, [clearPairingCredentials])

  const changeDeviceMethod = (manual: boolean) => {
    clearPairingCredentials()
    setStatus({ state: 'idle' })
    setControlError(null)
    setManualConnection(manual)
    if (!manual) {
      stepHeading.current?.focus()
    }
  }

  const selectionCounts = <span className="library-transfer-selection-counts">
    <span><DocumentIcon />{t('libraryTransfer.selectedDocumentsCount', { count: effectiveDocumentIds.length })}</span>{' '}
    <span><HeadphonesIcon />{t('libraryTransfer.selectedAudiobooksCount', { count: selectedAudiobookIds.length })}</span>
  </span>
  const pairingSelectionHelp = mode === 'send' && !hasContent
    ? t(!documentsLoaded ? 'libraryTransfer.loadingDocuments' : documentsLoadFailed ? 'libraryTransfer.documentsLoadFailed'
      : audiobooksState === 'loading' ? 'libraryTransfer.loadingAudiobooks' : 'libraryTransfer.selectAtLeastOne')
    : null
  let connectionHelp: string | undefined
  if (networksLoading) {
    connectionHelp = t('libraryTransfer.loadingNetworks')
  } else if (networkError) {
    connectionHelp = t('libraryTransfer.networkUnavailable')
  } else if (needsNetworkSelection) {
    connectionHelp = t('libraryTransfer.chooseNetwork')
  } else if (selectingPeer) {
    connectionHelp = t('libraryTransfer.checkingDevice')
  } else if (showsPairingCode && !validPort) {
    connectionHelp = t('libraryTransfer.invalidPort')
  } else if (!showsPairingCode && needsPairingCode) {
    connectionHelp = t('libraryTransfer.codeRequired')
  }

  const pairingDescription = mode === 'send'
    ? showsPairingCode ? 'senderListensDescription' : 'sendDescription'
    : showsPairingCode ? 'receiveDescription' : 'receiverConnectsDescription'
  const pairingAction = showsPairingCode ? 'showPairingDetails' : mode === 'send' ? 'startSending' : 'receive'
  const switchPairing = <button type="button" className="library-transfer-secondary-action library-transfer-switch-pairing" disabled={busy} onClick={() => {
    void selectConnectionMode(connectionMode === 'push' ? 'pull' : 'push')
  }}>
    <PairingCodeIcon />{t(showsPairingCode ? 'libraryTransfer.enterCodeInstead' : 'libraryTransfer.showCodeInstead')}
  </button>
  const fileRecommended = networkError && !hasNetwork && showPairingSetup
  const switchToFile = mode && <button type="button" className={fileRecommended ? 'app-dialog-submit library-transfer-primary' : 'library-transfer-secondary-action'} disabled={busy} onClick={() => {
    void selectMode(mode, true)
  }}>
    {mode === 'send' ? <ExportIcon /> : <ImportIcon />}
    {t('libraryTransfer.useTransferFile')}
  </button>

  let completion: ReactNode
  if (status.state === 'exported') {
    completion = <LibraryTransferCompletion headingRef={stepHeading} kind="export" result={status.result} />
  } else if (status.state === 'imported') {
    completion = <LibraryTransferCompletion headingRef={stepHeading} kind="receive" result={status.result} />
  } else if (networkStatus?.state === 'complete') {
    if (networkStatus.role === 'sender') {
      completion = <LibraryTransferCompletion headingRef={stepHeading} kind="send" status={networkStatus} />
    } else if (networkStatus.result) {
      completion = <LibraryTransferCompletion headingRef={stepHeading} kind="receive" result={networkStatus.result} />
    }
  }
  const showNetworkSession = !completion && networkFlowVisible
  const showFileImport = mode === 'receive' && fileMode && !completed && !networkFlowVisible
  const visibleNetworkStatus = statusUnavailable && networkStatus ? {
    ...networkStatus,
    listenerReady: false,
    canRetry: false,
  } : networkStatus

  return (
    <AppDialog
      className={['library-transfer-dialog', mode && 'library-transfer-dialog-task', choosingContent && 'library-transfer-dialog-picker'].filter(Boolean).join(' ')}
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
        <h3 ref={stepHeading} tabIndex={-1}><DevicesIcon /><span>{t('libraryTransfer.nearbyTitle')}</span></h3>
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
        <h3><DocumentIcon /><span>{t('libraryTransfer.fileMethod')}</span></h3>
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

      {showPairingSetup && <section className="library-transfer-primary-section library-transfer-network">
        <header>
          {mode === 'send' && <small id={stepId} className="library-transfer-step">{t('libraryTransfer.stepOf', {
            step: 2,
            total: 2,
          })}</small>}
          <h3 ref={stepHeading} tabIndex={-1} aria-describedby={mode === 'send' ? stepId : undefined}>{t('libraryTransfer.pairDevices')}</h3>
        </header>
        {mode === 'send' && <div className="library-transfer-selection-summary library-transfer-pairing-selection">
          <div><p>{selectionCounts}</p>
            {requiredDocumentIds.size > 0 && <small>{t('libraryTransfer.selectionIncludesSources')}</small>}
          </div>
          <button type="button" disabled={busy} onClick={() => void goBack()}><EditIcon /><span>{t('libraryTransfer.changeSelection')}</span></button>
        </div>}
        {(showsPairingCode || choosingPeer) && <p>{t(`libraryTransfer.${pairingDescription}`)}</p>}
        {!hasNetwork && <p id={connectionHelpId} role="status" className={networksLoading ? 'library-transfer-status library-transfer-status-busy' : undefined}>
          {networksLoading && <span className="spinner" aria-hidden="true" />}<span>{connectionHelp}</span>
        </p>}
        {fileRecommended && switchToFile}
        {showPeerConnection && <>
          {choosingPeer && <NearbySessions key={`${networkId}:${connectionMode}`} interfaceId={networkId} mode={connectionMode} disabled={busy}
            onSelectionPending={handlePeerSelectionPending}
            onManual={() => changeDeviceMethod(true)}
            onSelect={(address, name) => {
              setSourceAddress(address)
              setPeerName(name)
              setPairingCode('')
              setStatus({ state: 'idle' })
            }} />}
          {!manualConnection && hasPeerAddress && <div className="library-transfer-selection-summary library-transfer-selected-device">
            <p role="status"><small>{t('libraryTransfer.selectedPeer')}</small><strong><bdi>{peerName || sourceAddress}</bdi></strong></p>
            <button type="button" disabled={busy} onClick={() => changeDeviceMethod(false)}>{t('libraryTransfer.chooseAnotherDevice')}</button>
          </div>}
          {showPairingFields && <div className="library-transfer-pairing-card">
            {manualConnection && <>
              <p id={manualHelpId}>{t('libraryTransfer.manualAddressHelp')}</p>
              <label className="library-transfer-pairing-fields"><span>{t('libraryTransfer.peerAddress')}</span>
                <input type="text" dir="ltr" ref={manualAddressInput} value={sourceAddress} disabled={busy} placeholder="192.168.1.20:53318"
                  autoCorrect="off" autoCapitalize="none" spellCheck={false} aria-describedby={manualHelpId}
                  onChange={event => {
                    setSourceAddress(event.target.value)
                    setStatus({ state: 'idle' })
                  }} />
              </label>
            </>}
            <label className="library-transfer-pairing-fields"><span>{t('libraryTransfer.pairingCode')}</span>
              <input type="text" dir="ltr" ref={!manualConnection ? focusPairingCode : undefined} value={pairingCode} disabled={busy || selectingPeer} autoCapitalize="characters" autoCorrect="off" spellCheck={false}
                placeholder="ABCD-EFGH-JKLM" aria-invalid={pairingCode.length === 14 && !validCode} aria-describedby={needsPairingCode ? connectionHelpId : undefined} onChange={event => {
                  setPairingCode(formatPairingCode(event.target.value))
                  setStatus({ state: 'idle' })
                }} />
            </label>
            {connectionHelp && <p id={connectionHelpId} role="status">{connectionHelp}</p>}
          </div>}
          {selectingPeer && <p role="status" className="library-transfer-status library-transfer-status-busy"><span className="spinner" aria-hidden="true" /><span>{connectionHelp}</span></p>}
        </>}
        {hasNetwork && showsPairingCode && connectionHelp && <p id={connectionHelpId} role="status">{connectionHelp}</p>}
        {pairingSelectionHelp && <p id={selectionHelpId} className={documentsLoadFailed ? 'app-dialog-error' : 'library-transfer-info-note'} role={documentsLoadFailed ? 'alert' : 'status'}>
          {documentsLoadFailed ? <WarningIcon /> : <InfoIcon />}<span>{pairingSelectionHelp}</span>
        </p>}
        <TransferStatusMessage status={status} />
        {showPairingAction && <button type="button" className="app-dialog-submit library-transfer-primary"
          disabled={!canStartPairing}
          aria-describedby={[connectionHelp ? connectionHelpId : '', pairingSelectionHelp ? selectionHelpId : ''].filter(Boolean).join(' ') || undefined}
          onClick={() => void handleStartNetwork()}>
          {showsPairingCode ? <PairingCodeIcon /> : mode === 'send' ? <SendIcon /> : <ReceiveIcon />}
          {t(`libraryTransfer.${pairingAction}`)}
        </button>}
        {!fileRecommended && <div className="library-transfer-secondary-actions">
          <p>{t('libraryTransfer.codeDirectionHelp')}</p>
          {!showsPairingCode && manualConnection && <button type="button" className="library-transfer-secondary-action" disabled={busy}
            onClick={() => changeDeviceMethod(false)}><SearchIcon />{t('libraryTransfer.nearbyInstead')}</button>}
          {switchPairing}
          {switchToFile}
        </div>}
        <TransferDisclosure className="library-transfer-alternate" title={t('libraryTransfer.networkSettings')} openForRecovery={Boolean(networkNeedsAttention)}>
          <div className="library-transfer-alternate-content">
            <span className="library-transfer-field-label">{t('libraryTransfer.network')}</span>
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
                  clearPairingCredentials()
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
            {showsPairingCode && <label className="library-transfer-pairing-fields library-transfer-port">
              <span>{t('libraryTransfer.port')}</span>
              <input type="text" inputMode="numeric" dir="ltr" value={port} disabled={busy} aria-invalid={!validPort} aria-describedby={portHelpId}
                onChange={event => {
                  setPort(event.target.value)
                  if (status.state === 'error' && status.portInUse) {
                    setStatus({ state: 'idle' })
                  }
                }} />
              <small id={portHelpId}>{t('libraryTransfer.invalidPort')}</small>
            </label>}
          </div>
        </TransferDisclosure>
      </section>}
      {statusUnavailable && busy && <p role="alert" className="app-dialog-error">{t('libraryTransfer.statusUnavailable')}</p>}
      {mode && <div className="library-transfer-actions">
        {completion}
        {showNetworkSession && <>
          <LibraryNetworkFlow headingRef={stepHeading} role={mode === 'send' ? 'sender' : 'receiver'}
            starting={starting} status={visibleNetworkStatus} locale={locale}
            cancelling={cancelling} dismissing={dismissing} retrying={retrying}
            onExit={() => void handleCancelNetwork()} onRetry={() => void handleRetryNetwork()} />
          {showPairingAlternatives &&
            <section className="library-transfer-secondary-actions">{switchPairing}{switchToFile}</section>}
          {networkActive && networkStatus?.state === 'waitingResume' && <p>{t('libraryTransfer.cancelToUseFile')}</p>}
        </>}
        {choosingContent && <section className="library-transfer-primary-section library-transfer-choose">
          <header>
            {!fileMode && <small id={stepId} className="library-transfer-step">{t('libraryTransfer.stepOf', {
              step: 1,
              total: 2,
            })}</small>}
            <h3 ref={stepHeading} tabIndex={-1} aria-describedby={!fileMode ? stepId : undefined}>{t('libraryTransfer.chooseContent')}</h3>
          </header>
          <Tabs className="library-transfer-categories" selectedKey={contentCategory} onSelectionChange={key => {
            if (key === 'documents' || key === 'audiobooks') {
              setContentCategory(key)
            }
          }}>
            <TabList ref={categoryTabs} className="library-transfer-category-tabs" aria-label={t('libraryTransfer.chooseContent')}>
              <Tab id="documents"><strong>{t('libraryTransfer.documentsTab')}</strong>
                <small>{documentsLoaded && !documentsLoadFailed ? t('libraryTransfer.pickerCount', {
                  selected: effectiveDocumentIds.length,
                  count: documents.length,
                }) : t(documentsLoadFailed ? 'libraryTransfer.unavailable' : 'libraryTransfer.loadingCategory')}</small>
              </Tab>
              <Tab id="audiobooks"><strong>{t('libraryTransfer.audiobooksTab')}</strong>
                <small>{audiobooksState === 'ready' ? t('libraryTransfer.pickerCount', {
                  selected: selectedAudiobookIds.length,
                  count: savedAudiobooks.length,
                }) : t(audiobooksState === 'failed' ? 'libraryTransfer.unavailable' : 'libraryTransfer.loadingCategory')}</small>
              </Tab>
            </TabList>
            {!documentsLoaded && <p role="status" className="library-transfer-status library-transfer-status-busy"><span className="spinner" aria-hidden="true" /><span>{t('libraryTransfer.loadingDocuments')}</span></p>}
            {documentsLoadFailed && <div className="library-transfer-panel-message">
              <p className="app-dialog-error" role="alert">{t('libraryTransfer.documentsLoadFailed')}</p>
              <button type="button" className="app-dialog-cancel" onClick={() => retryCatalogue(loadContent)}><RetryIcon />{t('common.retry')}</button>
            </div>}
            {sendSelectionReady && audiobooksState === 'failed' && <div className="library-transfer-panel-message">
              <p className="app-dialog-error" role="alert">{t('libraryTransfer.audiobooksLoadFailed')}</p>
              <button type="button" className="app-dialog-cancel" onClick={() => retryCatalogue(loadAudiobooks)}><RetryIcon />{t('common.retry')}</button>
            </div>}
            <TabPanel id="documents" className="library-transfer-category-panel">
              {sendSelectionReady && <TransferPickerList items={documents} selectedIds={selectedDocumentIds}
                requiredIds={requiredDocumentIds} filter={documentFilter} onFilterChange={setDocumentFilter}
                onSelectionChange={setSelectedDocumentIds} locale={locale} disabled={busy}
                searchLabel={t('libraryTransfer.searchDocuments')}
                emptyLabel={t('libraryTransfer.emptyDocuments')}
                renderMeta={document => <>
                  <span dir="ltr">{document.format.toUpperCase()}</span>
                  {requiredDocumentIds.has(document.id) && <span>{t('libraryTransfer.requiredByAudiobook')}</span>}
                </>} />}
            </TabPanel>
            <TabPanel id="audiobooks" className="library-transfer-category-panel">
              {audiobooksState === 'loading' && <p role="status" className="library-transfer-status library-transfer-status-busy"><span className="spinner" aria-hidden="true" /><span>{t('libraryTransfer.loadingAudiobooks')}</span></p>}
              {audiobooksState === 'ready' && <TransferPickerList items={savedAudiobooks} selectedIds={selectedAudiobookIds}
                filter={audiobookFilter} onFilterChange={setAudiobookFilter} onSelectionChange={setSelectedAudiobookIds}
                locale={locale} disabled={busy || !sendSelectionReady} searchLabel={t('libraryTransfer.searchAudiobooks')}
                emptyLabel={t('libraryTransfer.emptyAudiobooks')}
                renderMeta={record => <>
                  {record.audioDurationSec && record.audioDurationSec > 0 ? <span dir="ltr">{formatDuration(record.audioDurationSec)}</span> : null}
                  {record.wavBytes && record.wavBytes > 0 ? <span>{formatBytes(record.wavBytes, locale)}</span> : null}
                  {documents.some(document => document.url === record.documentUrl) && <span>{t('libraryTransfer.includesSourceDocument')}</span>}
                  <span dir="auto">{getTtsModel(FALLBACK_TTS_MODELS, record.modelId).name}</span>
                  <span dir="auto">{getTtsVoiceName(FALLBACK_TTS_MODELS, record.modelId, record.voice)}</span>
                  {record.speed !== 1 && <span dir="ltr">{formatSpeedLabel(record.speed)}</span>}
                  {record.textPreprocessor && record.textPreprocessor !== TEXT_PREPROCESSOR_NONE && <span>{formatTextPreprocessorLabel(t, record.textPreprocessor)}</span>}
                </>} />}
            </TabPanel>
          </Tabs>
          <div className="library-transfer-picker-footer">
            {selectionEmpty && (
              <p id={selectionHelpId} role="status" className="library-transfer-info-note"><InfoIcon /><span>{t(documents.length || savedAudiobooks.length || audiobooksState === 'failed' ? 'libraryTransfer.selectContentHint' : 'libraryTransfer.emptyLibrary')}</span></p>
            )}
            {!selectionEmpty && <p className="library-transfer-selection-summary" role="status">
              {selectionCounts}
              {requiredDocumentIds.size > 0 && <small>{t('libraryTransfer.selectionIncludesSources')}</small>}
            </p>}
            {fileMode ? <>
              <p id={exportPrivacyId} className="library-transfer-privacy-note">{t('libraryTransfer.exportPrivacy')}</p>
              <TransferStatusMessage status={status} />
              <button type="button" className="app-dialog-submit library-transfer-primary"
                disabled={busy || !canSendSelection}
                aria-busy={status.state === 'exporting' || undefined}
                aria-describedby={selectionEmpty ? `${selectionHelpId} ${exportPrivacyId}` : exportPrivacyId}
                onClick={() => void handleExport()}>
                {t(status.state === 'error' && status.chooseAnotherLocation ? 'libraryTransfer.chooseAnotherLocation' : 'libraryTransfer.export')}
              </button>
              {status.state === 'exporting' && (progress?.phase === 'preparingFile'
                ? <TransferPreparationMessage />
                : <p role="status">{t('libraryTransfer.chooseSaveLocation')}</p>)}
              <button type="button" className="library-transfer-secondary-action" disabled={busy} onClick={() => void selectMode('send')}><SearchIcon />{t('libraryTransfer.nearbyInstead')}</button>
            </> : <>
              <TransferStatusMessage status={status} />
              <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy || !canSendSelection}
                aria-describedby={selectionEmpty ? selectionHelpId : undefined}
                onClick={() => {
                  setStatus({ state: 'idle' })
                  setProgress(null)
                  setShowConnection(true)
                }}>
                {t('libraryTransfer.continueToConnection')}<ChevronIcon direction="end" />
              </button>
              <button type="button" className="library-transfer-secondary-action" disabled={busy} onClick={() => void selectMode('send', true)}><ExportIcon />{t('libraryTransfer.useTransferFile')}</button>
            </>}
          </div>
        </section>}
        {showFileImport && <section className="library-transfer-primary-section">
          <header><h3 ref={stepHeading} tabIndex={-1}>{t('libraryTransfer.importHeading')}</h3></header>
          <p>{t('libraryTransfer.importDescription')}</p>
          <TransferStatusMessage status={status} />
          <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy}
            aria-busy={status.state === 'importing' || undefined} onClick={() => void handleImport()}>
            <ImportIcon />{t('libraryTransfer.import')}
          </button>
          {status.state === 'importing' && (progress?.operation === 'import'
            ? <TransferProgressMessage progress={progress} locale={locale} />
            : <p role="status">{t('libraryTransfer.chooseFileInPicker')}</p>)}
          <button type="button" className="library-transfer-secondary-action" disabled={busy} onClick={() => void selectMode('receive')}><SearchIcon />{t('libraryTransfer.nearbyInstead')}</button>
        </section>}
        {completed && <section className="library-transfer-primary-section">
          {controlError && <p role="alert" className="app-dialog-error">{controlError}</p>}
          {importRefreshPending && <p role="status" className="library-transfer-status library-transfer-status-busy"><span className="spinner" aria-hidden="true" /><span>{t('libraryTransfer.refreshingLibrary')}</span></p>}
          <div className="library-transfer-result-actions">
            {fileMode && mode === 'receive' && <button type="button" className="library-transfer-secondary-action" disabled={busy}
              onClick={() => void handleImport()}>{t('libraryTransfer.chooseAnotherFile')}</button>}
            <button type="button" className="app-dialog-submit library-transfer-primary" disabled={busy} onClick={() => void selectMode(null)}>{t('common.done')}</button>
          </div>
        </section>}
      </div>}

      {!completed && controlError && <p role="alert" className="app-dialog-error">{controlError}</p>}
      {progressUnavailable && status.state === 'importing' && <p role="status">{t('libraryTransfer.diagnostics.progressUnavailable')}</p>}
      {showTransferReport &&
        <TransferDiagnostics active={busy && ownershipState !== 'failed'} revision={`${status.state}:${networkStatus?.state ?? ''}`} />}
    </AppDialog>
  )
}

function TransferProgressMessage({ progress, locale }: { progress: LibraryTransferProgress;
  locale: string }) {
  const { t } = useTranslation()
  const { phase, bytesProcessed, bytesTotal, itemsProcessed, itemsTotal } = progress
  const showsBytes = bytesProcessed !== undefined && bytesTotal !== undefined
  const showsItems = itemsProcessed !== undefined && itemsTotal !== undefined
  const value = showsBytes ? bytesProcessed : showsItems ? itemsProcessed : undefined
  const max = showsBytes ? bytesTotal : showsItems ? itemsTotal : undefined
  let message = t('libraryTransfer.importing')
  if (phase === 'readingFile') {
    message = t('libraryTransfer.readingTransferFile')
  } else if (phase === 'connecting') {
    message = t('libraryTransfer.progressConnecting')
  } else if (phase === 'receiving' && showsBytes) {
    message = t('libraryTransfer.progressReceiving', {
      processed: formatBytes(bytesProcessed, locale),
      total: formatBytes(bytesTotal, locale),
    })
  } else if (phase === 'verifying') {
    message = t('libraryTransfer.progressVerifying')
  } else if (showsItems && (phase === 'importingDocuments' || phase === 'restoringAudiobooks')) {
    message = t(phase === 'importingDocuments' ? 'libraryTransfer.progressImportingDocuments' : 'libraryTransfer.progressRestoringAudiobooks', {
      processed: itemsProcessed,
      total: itemsTotal,
    })
  }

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
  const showRetry = status?.canRetry && status.state !== 'outcomeUnknown'
  const cancellable = !active || status?.cancellable
  const showCancel = active || starting
  const reviewSelection = status?.error?.code === AUDIOBOOK_SELECTION_CHANGED
  const exitStyle = showCancel ? 'app-dialog-submit app-dialog-submit-danger library-transfer-cancel'
    : status?.state === 'outcomeUnknown' ? 'library-transfer-secondary-action' : 'app-dialog-submit library-transfer-primary'
  return <section className="library-transfer-primary-section library-transfer-guided">
    <header><h3 ref={headingRef} tabIndex={-1}>{t(role === 'receiver' ? 'libraryTransfer.receiveTitle' : 'libraryTransfer.sendTitle')}</h3></header>
    {starting || status?.state === 'preparing' || status?.state === 'binding' ? <TransferPreparationMessage receiving={role === 'receiver'} />
      : <LibraryNetworkStatusMessage status={status} locale={locale} />}
    {showRetry && <button type="button" className="app-dialog-submit library-transfer-primary" disabled={cancelling || dismissing || retrying} onClick={onRetry}><RetryIcon />{t('common.retry')}</button>}
    <button type="button" disabled={starting || cancelling || dismissing || !cancellable} onClick={onExit} className={exitStyle}>
      {showCancel ? <CloseIcon /> : reviewSelection ? <EditIcon /> : <RetryIcon />}
      {t(cancelling ? 'libraryTransfer.cancelling' : showCancel ? 'libraryTransfer.cancelTransfer'
        : reviewSelection ? 'libraryTransfer.changeSelection' : 'libraryTransfer.tryPairingAgain')}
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
  return status.state === 'error'
    ? <p className="app-dialog-error" role="alert" dir="auto">{status.message}</p>
    : null
}

type LibraryTransferCompletionProps = { headingRef?: Ref<HTMLHeadingElement> } & (
  | { kind: 'send';
    status: LibraryTransferNetworkStatus }
  | { kind: 'export';
    result: LibraryTransferExportResult }
  | { kind: 'receive';
    result: LibraryTransferImportResult })

/** A sender sees package counts. Only the receiving device can report which items it restored. */
export function LibraryTransferCompletion({ headingRef, ...props }: LibraryTransferCompletionProps) {
  const { t } = useTranslation()
  const result = props.kind === 'receive' ? props.result : null
  const failed = (result?.failed ?? 0) + (result?.audiobooksFailed ?? 0)
  const organizationFailures = result?.organizationFailures ?? 0
  const hasIssues = failed > 0 || organizationFailures > 0
  const imported = (result?.imported ?? 0) + (result?.audiobooksImported ?? 0)
  const skipped = (result?.skipped ?? 0) + (result?.audiobooksSkipped ?? 0)
  let title = t('libraryTransfer.completionNone')
  if (props.kind === 'export') {
    title = t('libraryTransfer.exportCompleteTitle')
  } else if (props.kind === 'send') {
    title = t('libraryTransfer.sendCompleteTitle')
  } else if (failed === 0 && organizationFailures > 0 && imported + skipped > 0) {
    title = t('libraryTransfer.completionOrganizationIssuesTitle')
  } else if (imported > 0) {
    title = t(hasIssues ? 'libraryTransfer.completionPartialTitle' : 'libraryTransfer.completionTitle')
  } else if (!hasIssues && skipped > 0) {
    title = t('libraryTransfer.completionAlreadyPresent')
  }
  const noItemsImported = props.kind === 'receive' && imported === 0 && skipped === 0

  return (
    <section
      className={`library-transfer-completion${hasIssues ? ' library-transfer-completion-issues' : ''}`}
      role="status"
      aria-live="polite"
    >
      <div className="library-transfer-completion-heading">
        <span className="library-transfer-completion-icon" aria-hidden="true">
          {hasIssues ? '!' : noItemsImported ? <InfoIcon /> : '✓'}
        </span>
        <h3 ref={headingRef} tabIndex={-1}>{title}</h3>
      </div>
      {props.kind === 'export' ? <>
        <p>{t('libraryTransfer.exportDescription')}</p>
        <p className="library-transfer-privacy-note">{t('libraryTransfer.exportPrivacy')}</p>
        <div className="library-transfer-result">
          <span>{t('libraryTransfer.exportComplete', { count: props.result.documents })}</span>
          {props.result.audiobooks > 0 && <span>{t('libraryTransfer.audiobooksExported', { count: props.result.audiobooks })}</span>}
        </div>
      </> : props.kind === 'send' ? (
        <>
          <p>{t('libraryTransfer.sendComplete')}</p>
          {(props.status.documents > 0 || props.status.audiobooks > 0) && (
            <div className="library-transfer-selection-counts library-transfer-sent-counts">
              {props.status.documents > 0 && <span><DocumentIcon />{t('libraryTransfer.documentsSent', { count: props.status.documents })}</span>}{' '}
              {props.status.audiobooks > 0 && <span><HeadphonesIcon />{t('libraryTransfer.audiobooksSent', { count: props.status.audiobooks })}</span>}
            </div>
          )}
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
          {organizationFailures > 0 && (
            <span>{t('libraryTransfer.organizationFailures', { count: organizationFailures })}</span>
          )}
          {props.result.failures.length > 0 && (
            <TransferDisclosure title={t('libraryTransfer.failureDetails')}>
              <ul>
                {props.result.failures.map((failure, index) => (
                  <li key={`${failure.item}-${index}`}>
                    <bdi>{failure.item}</bdi>: <span dir="auto">{failure.error}</span>
                  </li>
                ))}
              </ul>
            </TransferDisclosure>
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
    return <p className="library-transfer-warning" role="alert"><WarningIcon /><span>{t('libraryTransfer.outcomeUnknown')}</span></p>
  }
  if (status.state === 'expired') {
    return <p className="library-transfer-warning" role="alert"><WarningIcon /><span>{t('libraryTransfer.expired')}</span></p>
  }
  if (status.state === 'failed') {
    return <p className="app-dialog-error" role="alert" dir="auto">{formatTransferError(status.error, locale, t)}</p>
  }
  let phaseMessage = t('libraryTransfer.progressConnecting')
  switch (status.state) {
    case 'waitingResume':
      phaseMessage = t(status.canRetry ? 'libraryTransfer.retryFromThisDevice' : 'libraryTransfer.waitingToResume')
      break
    case 'waiting':
      phaseMessage = t('libraryTransfer.waitingForReceiver')
      break
    case 'finishingImport':
      phaseMessage = t('libraryTransfer.finishingImport')
      break
    case 'awaitingResult':
      phaseMessage = t('libraryTransfer.awaitingResult')
      break
    case 'verifying':
      phaseMessage = t('libraryTransfer.progressVerifying')
      break
  }
  const copying = status.state === 'sending' || status.state === 'receiving'
  const manualAddressNeeded = !status.discovery
    || ['denied', 'limited', 'unsupported', 'unavailable'].includes(status.discovery.state)
  return <div className="library-transfer-session">
    {status.receiverProgress ? <TransferProgressMessage progress={status.receiverProgress} locale={locale} />
      : <div role="status" aria-live="polite">
        <span>{copying ? t(status.role === 'sender' ? 'libraryTransfer.progressSending' : 'libraryTransfer.progressReceiving', {
          processed: formatBytes(status.bytesTransferred, locale),
          total: formatBytes(status.packageBytes, locale),
        }) : phaseMessage}</span>
        {copying && <progress aria-label={t(status.role === 'sender' ? 'libraryTransfer.sending' : 'libraryTransfer.receiving')} value={status.packageBytes > 0 ? status.bytesTransferred : undefined} max={status.packageBytes || undefined} />}
      </div>}
    {status.error && <p className="app-dialog-error" role="alert" dir="auto">{formatTransferError(status.error, locale, t)}</p>}
    {status.listenerReady && <>
      <div className="library-transfer-code" role="status">
        {status.discovery?.state === 'advertising' && status.discovery.name && <p>
          {t('libraryTransfer.nearby.sessionName')}: <strong><bdi>{status.discovery.name}</bdi></strong>
        </p>}
        <span>{t('libraryTransfer.pairingCode')}</span><code dir="ltr">{status.code}</code>
        {status.expiresAtMs && <small>{t('libraryTransfer.expiresAt', { time: new Intl.DateTimeFormat(locale, { timeStyle: 'short' }).format(status.expiresAtMs) })}</small>}
      </div>
      <p>{t(status.role === 'receiver' ? 'libraryTransfer.receiverPairingStep' : 'libraryTransfer.senderPairingStep')}</p>
      {manualAddressNeeded && <p role="status">{t('libraryTransfer.showAddressForManual')}</p>}
      <TransferDisclosure title={t('libraryTransfer.peerAddress')}><p>{status.addresses.map(address => <code key={address} dir="ltr">{address}<br /></code>)}</p></TransferDisclosure>
    </>}
    <p className="library-transfer-info-note" role="note"><InfoIcon /><span>{t(status.listenerReady ? 'libraryTransfer.keepOpen' : 'libraryTransfer.keepTransferOpen')}</span></p>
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
  if (isLibraryTransferErrorPayload(error) && error.code === AUDIOBOOK_SELECTION_CHANGED) {
    return t('libraryTransfer.audiobookSelectionChanged')
  }
  if (isLibraryTransferErrorPayload(error)) {
    return error.message
  }
  return error instanceof Error ? error.message : String(error)
}
