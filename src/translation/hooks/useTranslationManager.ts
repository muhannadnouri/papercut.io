import { useCallback, useEffect, useRef, useState } from 'react'
import {
  deleteTranslatedDocument,
  discardTranslationCheckpoint,
  getTranslationModelStatus,
  installTranslationModel,
  cancelTranslationJob,
  listenTranslationModelInstallProgress,
  listenTranslationProgress,
  getTranslationCapabilities,
  listTranslatedDocuments,
  listTranslationCheckpoints,
  removeTranslationModel,
  startTranslationJob,
  TranslationError,
  type TranslatedDocumentInfo,
  type TranslationCapabilities,
  type TranslationCheckpoint,
  type TranslationDeleteResult,
  type TranslationJobProgress,
  type TranslationModelInstallProgress,
  type TranslationModelInstallResult,
  type TranslationModelRemoveResult,
  type TranslationModelStatus,
  type TranslationStartRequest,
  type TranslationStartResult,
} from '../api/nativeTranslation'
import { translationErrorMessage, translationLibraryRefreshError } from '../utils/errors'

interface TranslationStartState {
  retryingOriginals?: boolean
  documentTitle?: string
  terminalStatus?: 'cancelled' | 'failed'
  cancelling: boolean
  checking: boolean
  jobId: string
  progress: TranslationJobProgress | null
  result: TranslationStartResult | null
  message: string
}

interface TranslationModelInstallState {
  installingModelId: string
  progress: TranslationModelInstallProgress | null
  result: TranslationModelInstallResult | null
  message: string
}

interface TranslationModelRemoveState {
  removingModelId: string
  result: TranslationModelRemoveResult | null
  message: string
}

interface TranslationManagerState {
  checkpoints: TranslationCheckpoint[]
  onDiscardCheckpoint: (request: TranslationStartRequest) => Promise<void>
  capabilities: TranslationCapabilities | null
  deleteState: TranslationDeleteResult | null
  error: string
  loading: boolean
  modelInstallState: TranslationModelInstallState
  modelRemoveState: TranslationModelRemoveState
  showModelInstalledNotice: boolean
  dismissModelInstalledNotice: () => void
  modelStatuses: Record<string, TranslationModelStatus>
  startState: TranslationStartState
  readerIsOriginal: boolean
  translatedDocuments: TranslatedDocumentInfo[]
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onInstallTranslationModel: (modelId: string) => Promise<void>
  onRemoveTranslationModel: (modelId: string) => Promise<void>
  onCancelTranslation: () => Promise<void>
  onStartTranslationPreflight: (request: TranslationStartRequest, documentTitle: string) => Promise<void>
  refresh: () => Promise<void>
}

interface TranslationManagerOptions {
  readerUrl?: string | null
  enabled: boolean
  onDocumentLibraryChanged?: (changedDocumentUrl?: string) => Promise<void>
}

// Coordinate native job and install events with the translation panel and Library.
export function useTranslationManager({
  enabled,
  readerUrl,
  onDocumentLibraryChanged,
}: TranslationManagerOptions): TranslationManagerState {
  const jobPending = useRef(false)
  const finishedModelInstalls = useRef(new Set<string>())
  const [showModelInstalledNotice, setShowModelInstalledNotice] = useState(false)
  const dismissModelInstalledNotice = useCallback(() => setShowModelInstalledNotice(false), [])

  const finishModelInstall = useCallback((modelId: string) => {
    if (finishedModelInstalls.current.has(modelId)) {
      return
    }
    finishedModelInstalls.current.add(modelId)
    setShowModelInstalledNotice(true)
  }, [])

  useEffect(() => {
    if (!showModelInstalledNotice) {
      return
    }
    const timer = window.setTimeout(dismissModelInstalledNotice, 5000)
    return () => window.clearTimeout(timer)
  }, [showModelInstalledNotice, dismissModelInstalledNotice])

  const [checkpoints, setCheckpoints] = useState<TranslationCheckpoint[]>([])
  const [capabilities, setCapabilities] = useState<TranslationCapabilities | null>(null)
  const [translatedDocuments, setTranslatedDocuments] = useState<TranslatedDocumentInfo[]>([])
  const [originalReaderUrl, setOriginalReaderUrl] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const [deleteState, setDeleteState] = useState<TranslationDeleteResult | null>(null)
  const [modelStatuses, setModelStatuses] = useState<Record<string, TranslationModelStatus>>({})
  const [modelInstallState, setModelInstallState] = useState<TranslationModelInstallState>({
    installingModelId: '',
    progress: null,
    result: null,
    message: '',
  })
  const [modelRemoveState, setModelRemoveState] = useState<TranslationModelRemoveState>({
    removingModelId: '',
    result: null,
    message: '',
  })
  const [startState, setStartState] = useState<TranslationStartState>({
    cancelling: false,
    checking: false,
    jobId: '',
    progress: null,
    result: null,
    message: '',
  })

  // Read installed file status for the available model alongside the saved document list.
  const refresh = useCallback(async () => {
    setLoading(true)
    setError('')
    try {
      const [nextCapabilities, nextDocuments, nextCheckpoints] = await Promise.all([
        getTranslationCapabilities(),
        listTranslatedDocuments(),
        listTranslationCheckpoints(),
      ])
      const statusEntries = await Promise.all(
        nextCapabilities.models.map(async ({ id }) => [id, await getTranslationModelStatus(id)] as const),
      )
      setCheckpoints(nextCheckpoints)
      setCapabilities(nextCapabilities)
      setTranslatedDocuments(nextDocuments)
      setModelStatuses(Object.fromEntries(statusEntries))
    } catch (err) {
      setError(translationErrorMessage(err))
    } finally {
      setLoading(false)
    }
  }, [])

  const onDiscardCheckpoint = useCallback(async (request: TranslationStartRequest) => {
    setLoading(true)
    try {
      await discardTranslationCheckpoint(request)
      await refresh()
    } catch (err) {
      setError(translationErrorMessage(err))
      setLoading(false)
    }
  }, [refresh])

  // A draft can open directly from Library or search before Translation Setup ever loads.
  useEffect(() => {
    setOriginalReaderUrl(null)
    if (!readerUrl?.startsWith('/uploads/')) return
    let current = true
    void listTranslatedDocuments().then(docs => {
      if (current) {
        setTranslatedDocuments(docs)
        setOriginalReaderUrl(docs.some(doc => doc.documentUrl === readerUrl) ? null : readerUrl)
      }
    }).catch(err => { if (current) setError(translationErrorMessage(err)) })
    return () => { current = false }
  }, [readerUrl])

  // Refresh both document lists while reporting a Library refresh failure separately.
  const refreshGeneratedDocuments = useCallback(async (changedDocumentUrl?: string) => {
    await refresh()
    if (!onDocumentLibraryChanged) return
    try {
      await onDocumentLibraryChanged(changedDocumentUrl)
    } catch (err) {
      setError(translationLibraryRefreshError(err))
    }
  }, [onDocumentLibraryChanged, refresh])

  useEffect(() => {
    if (!enabled) return
    void refresh()
  }, [enabled, refresh])

  // A download can continue while the reader is outside Settings or Translate.
  const trackInstall = enabled || Boolean(modelInstallState.installingModelId)
  useEffect(() => {
    if (!trackInstall) return
    let disposed = false
    let unlisten: (() => void) | null = null
    void listenTranslationModelInstallProgress((progress) => {
      // Queued progress from a finished install must not relock its retry controls.
      if (disposed || finishedModelInstalls.current.has(progress.modelId)) return
      if (progress.status === 'installed') finishModelInstall(progress.modelId)
      setModelInstallState((current) => ({
        ...current,
        installingModelId: progress.status === 'installed' ? '' : progress.modelId,
        progress,
        message: progress.message,
      }))
      setModelStatuses((current) => {
        const existing = current[progress.modelId]
        if (!existing) return current
        return {
          ...current,
          [progress.modelId]: {
            ...existing,
            installing: progress.status !== 'installed',
            installed: progress.status === 'installed' ? true : existing.installed,
            hasStoredFiles: progress.status === 'installed' ? true : existing.hasStoredFiles,
            installedBytes: progress.status === 'installed' ? progress.totalBytes : existing.installedBytes,
          },
        }
      })
    }).then((cleanup) => {
      if (disposed) cleanup()
      else unlisten = cleanup
    }).catch((err) => {
      if (!disposed) setError(translationErrorMessage(err))
    })
    return () => {
      disposed = true
      if (unlisten) unlisten()
    }
  }, [trackInstall, finishModelInstall])

  // Keep the same listener while browsing another tab during a document job.
  const trackProgress = enabled || startState.checking
  useEffect(() => {
    if (!trackProgress) return
    let disposed = false
    let unlisten: (() => void) | null = null
    void listenTranslationProgress((progress) => {
      if (disposed) return
      setStartState((current) => {
        if (!current.checking || current.jobId !== progress.jobId) return current
        const terminal = ['ready', 'stored', 'completed', 'needs-review', 'failed', 'cancelled']
        if (current.progress && terminal.includes(current.progress.status)) return current
        return {
          ...current,
          progress: {
            ...progress,
            liveDraftBlocks: progress.liveDraftBlocks ?? current.progress?.liveDraftBlocks,
            preKeptFragments: progress.preKeptFragments ?? current.progress?.preKeptFragments,
            translatedPassages: progress.translatedPassages ?? current.progress?.translatedPassages,
            retainedOriginals: progress.retainedOriginals ?? current.progress?.retainedOriginals,
          },
          message: progress.message,
        }
      })
    }).then((cleanup) => {
      if (disposed) cleanup()
      else unlisten = cleanup
    }).catch((err) => {
      if (!disposed) setError(translationErrorMessage(err))
    })
    return () => {
      disposed = true
      if (unlisten) unlisten()
    }
  }, [trackProgress])

  // Capture the Library URL before its saved translation disappears from native storage.
  const onDeleteTranslatedDocument = useCallback(async (id: string) => {
    setDeleteState(null)
    const deletedDocumentUrl = translatedDocuments.find((doc) => doc.id === id)?.documentUrl
    try {
      const result = await deleteTranslatedDocument(id)
      setDeleteState(result)
      await refreshGeneratedDocuments(deletedDocumentUrl)
    } catch (err) {
      setDeleteState({
        id,
        deleted: false,
        bytesFreed: 0,
        message: translationErrorMessage(err),
      })
    }
  }, [refreshGeneratedDocuments, translatedDocuments])

  // Reopen progress for this install attempt and reconcile readiness with native storage.
  const onInstallTranslationModel = useCallback(async (modelId: string) => {
    setShowModelInstalledNotice(false)
    finishedModelInstalls.current.delete(modelId)
    setModelInstallState({
      installingModelId: modelId,
      progress: null,
      result: null,
      message: 'Preparing translation model download',
    })
    try {
      const result = await installTranslationModel(modelId)
      finishModelInstall(modelId)
      setModelInstallState({
        installingModelId: '',
        progress: {
          modelId,
          status: 'installed',
          message: 'Translation model installed',
          downloadedBytes: result.bytes,
          totalBytes: result.bytes,
          percent: 100,
        },
        result,
        message: 'Translation model installed',
      })
      await refresh()
    } catch (err) {
      finishedModelInstalls.current.add(modelId)
      // Failed installs may restore an older pack; re-check it instead of guessing readiness.
      try {
        const status = await getTranslationModelStatus(modelId)
        setModelStatuses(current => ({ ...current, [modelId]: status }))
      } catch {
        // Release the retry button while treating unverified files as unavailable.
        setModelStatuses(current => current[modelId]
          ? { ...current, [modelId]: { ...current[modelId], installed: false, installing: false } }
          : current)
      }
      setModelInstallState({
        installingModelId: '',
        progress: null,
        result: null,
        message: translationErrorMessage(err),
      })
    }
  }, [finishModelInstall, refresh])

  // Refresh catalog status after removal so retained files and runnable models stay accurate.
  const onRemoveTranslationModel = useCallback(async (modelId: string) => {
    setModelRemoveState({
      removingModelId: modelId,
      result: null,
      message: 'Removing translation model',
    })
    try {
      const result = await removeTranslationModel(modelId)
      setModelRemoveState({
        removingModelId: '',
        result,
        message: 'Translation model removed',
      })
      await refresh()
    } catch (err) {
      setModelRemoveState({
        removingModelId: '',
        result: null,
        message: translationErrorMessage(err),
      })
    }
  }, [refresh])

  // Assign the job ID before dispatch so progress and cancellation can identify it immediately.
  const onStartTranslationPreflight = useCallback(async (request: TranslationStartRequest, documentTitle: string) => {
    if (jobPending.current) return
    const jobId = createTranslationJobId()
    jobPending.current = true
    setStartState({
      retryingOriginals: Boolean(request.retryVariantId),
      documentTitle,
      cancelling: false,
      checking: true,
      jobId,
      progress: null,
      result: null,
      message: 'Preparing translation job',
    })
    try {
      const result = await startTranslationJob({ ...request, jobId })
      setStartState((current) => ({
        documentTitle,
        cancelling: false,
        checking: false,
        jobId: result.jobId,
        // The command result is authoritative even if its final progress event was lost.
        progress: current.jobId === result.jobId && current.progress ? {
          ...current.progress,
          status: result.status,
          percent: 100,
          completedSegments: current.progress.totalSegments,
        } : null,
        result,
        message: result.message,
      }))
      if (result.status === 'unchanged') {
        await refresh()
      } else {
        await refreshGeneratedDocuments()
      }
    } catch (err) {
      const status = err instanceof TranslationError && err.code === 'operation-cancelled' ? 'cancelled' : 'failed'
      setStartState((current) => ({
        documentTitle,
        cancelling: false,
        checking: false,
        jobId,
        terminalStatus: status,
        // Model-load failures can reject without a final event; keep counts but end the animation.
        progress: current.jobId === jobId && current.progress ? { ...current.progress, status } : null,
        result: null,
        message: translationErrorMessage(err),
      }))
      await refresh()
    } finally {
      jobPending.current = false
    }
  }, [refresh, refreshGeneratedDocuments])

  // Address the active native job by ID when cancellation is requested.
  const onCancelTranslation = useCallback(async () => {
    const jobId = startState.jobId
    if (!jobId || !startState.checking) return
    setStartState((current) => ({
      ...current,
      cancelling: true,
      message: 'Cancelling translation job',
    }))
    try {
      await cancelTranslationJob(jobId)
    } catch (err) {
      setStartState((current) => ({
        ...current,
        cancelling: false,
        message: translationErrorMessage(err),
      }))
    }
  }, [startState.checking, startState.jobId])

  return {
    checkpoints,
    onDiscardCheckpoint,
    capabilities,
    deleteState,
    error,
    loading,
    modelInstallState,
    modelRemoveState,
    modelStatuses,
    showModelInstalledNotice,
    dismissModelInstalledNotice,
    startState,
    readerIsOriginal: Boolean(readerUrl && readerUrl === originalReaderUrl),
    translatedDocuments,
    onDeleteTranslatedDocument,
    onInstallTranslationModel,
    onRemoveTranslationModel,
    onCancelTranslation,
    onStartTranslationPreflight,
    refresh,
  }
}

// Give progress and cancellation a shared ID even on runtimes without randomUUID.
function createTranslationJobId(): string {
  const cryptoValue = globalThis.crypto?.randomUUID?.()
  if (cryptoValue) return cryptoValue
  return 'translation-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2)
}
