import { useCallback, useEffect, useRef, useState } from 'react'
import i18n from '../../i18n'
import { useActionNotice, type ActionNoticeState } from '../../hooks/useActionNotice'
import {
  deleteTranslatedDocument,
  discardTranslationCheckpoint,
  exportTranslationPair,
  getTranslationModelStatus,
  installTranslationModel,
  cancelTranslationJob,
  listenTranslationModelInstallProgress,
  listenTranslationProgress,
  getTranslationCapabilities,
  listTranslatedDocuments,
  getTranslatedDocumentInfo,
  listTranslationCheckpoints,
  removeTranslationModel,
  startTranslationJob,
  TranslationError,
  type TranslatedDocumentInfo,
  type TranslationCapabilities,
  type TranslationCheckpoint,
  type TranslationJobProgress,
  type TranslationModelInstallProgress,
  type TranslationModelInstallResult,
  type TranslationModelRemoveResult,
  type TranslationModelStatus,
  type TranslationStartRequest,
  type TranslationStartResult,
} from '../api/nativeTranslation'
import { translationErrorMessage, translationLibraryRefreshError } from '../utils/errors'
import { isTerminalTranslationProgress } from '../utils/presentation'

export interface TranslationStartState {
  retryingOriginals?: boolean
  documentTitle?: string
  terminalStatus?: 'cancelled' | 'failed'
  cancelling: boolean
  checking: boolean
  jobId: string
  progress: TranslationJobProgress | null
  result: TranslationStartResult | null
  resultDismissed?: boolean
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
  onDismissTranslationResult: () => void
  capabilities: TranslationCapabilities | null
  actionNotice: ActionNoticeState | null
  dismissActionNotice: () => void
  exportingDocumentId: string
  error: string
  loading: boolean
  modelInstallState: TranslationModelInstallState
  modelRemoveState: TranslationModelRemoveState
  showModelInstalledNotice: boolean
  dismissModelInstalledNotice: () => void
  modelStatuses: Record<string, TranslationModelStatus>
  startState: TranslationStartState
  readerIsOriginal: boolean
  readerDraft: TranslatedDocumentInfo | null
  translatedDocuments: TranslatedDocumentInfo[]
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onExportTranslatedDocument: (doc: TranslatedDocumentInfo) => Promise<void>
  onInstallTranslationModel: (modelId: string) => Promise<void>
  onRemoveTranslationModel: (modelId: string) => Promise<void>
  onCancelTranslation: () => Promise<void>
  onStartTranslationPreflight: (request: TranslationStartRequest, documentTitle: string) => Promise<void>
  refresh: (options?: { throwOnError?: boolean }) => Promise<void>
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
  const refreshGeneration = useRef(0)
  const appliedRefreshGeneration = useRef(0)
  const jobPending = useRef(false)
  const [queuedCancel, setQueuedCancel] = useState<string | null>(null)
  const exportPending = useRef(false)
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
  const [reader, setReader] = useState<{ url: string, draft: TranslatedDocumentInfo | null } | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const { noticeState: actionNotice, dismissNotice: dismissActionNotice, showNotice: showActionNotice } = useActionNotice()
  const [exportingDocumentId, setExportingDocumentId] = useState('')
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

  const onDismissTranslationResult = useCallback(() => {
    setStartState(current => !current.checking && current.result && !current.resultDismissed
      ? { ...current, resultDismissed: true }
      : current)
  }, [])

  // Commit one inventory snapshot. A slower response can contain a draft a newer request deleted.
  const refresh = useCallback(async ({ throwOnError = false }: { throwOnError?: boolean } = {}) => {
    const generation = ++refreshGeneration.current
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
      if (generation !== refreshGeneration.current) {
        if (throwOnError && appliedRefreshGeneration.current < generation) {
          throw new Error('Translation refresh was superseded before reconciliation')
        }
        return
      }
      setCheckpoints(nextCheckpoints)
      setCapabilities(nextCapabilities)
      setTranslatedDocuments(nextDocuments)
      setModelStatuses(Object.fromEntries(statusEntries))
      appliedRefreshGeneration.current = generation
    } catch (err) {
      if (generation === refreshGeneration.current) setError(translationErrorMessage(err))
      if (throwOnError && appliedRefreshGeneration.current < generation) {
        throw err
      }
    } finally {
      if (generation === refreshGeneration.current) setLoading(false)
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
    setReader(null)
    if (!readerUrl?.startsWith('/uploads/')) return
    let current = true
    void getTranslatedDocumentInfo(readerUrl).then(draft => {
      if (current) setReader({ url: readerUrl, draft })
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
        if (current.progress && isTerminalTranslationProgress(current.progress.status)) return current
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
    dismissActionNotice()
    const deletedDocumentUrl = translatedDocuments.find((doc) => doc.id === id)?.documentUrl
    try {
      const result = await deleteTranslatedDocument(id)
      showActionNotice({
        status: result.deleted ? 'success' : 'error',
        message: result.deleted ? i18n.t('translation.status.documentDeleted') : result.message,
      })
      await refreshGeneratedDocuments(result.deleted ? deletedDocumentUrl : undefined)
    } catch (err) {
      showActionNotice({ status: 'error', message: translationErrorMessage(err) })
    }
  }, [dismissActionNotice, refreshGeneratedDocuments, showActionNotice, translatedDocuments])

  const onExportTranslatedDocument = useCallback(async ({ id, title }: TranslatedDocumentInfo) => {
    if (exportPending.current) return
    exportPending.current = true
    dismissActionNotice()
    setExportingDocumentId(id)
    try {
      if (await exportTranslationPair(id)) {
        showActionNotice({ status: 'success', message: i18n.t('translation.documents.exportSaved', { title }) })
      }
    } catch (err) {
      showActionNotice({ status: 'error', message: i18n.t('translation.documents.exportFailed', { title, detail: translationErrorMessage(err) }) })
    } finally {
      exportPending.current = false
      setExportingDocumentId('')
    }
  }, [dismissActionNotice, showActionNotice])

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
    setQueuedCancel(null)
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

  const sendCancel = useCallback(async (jobId: string) => {
    try {
      return await cancelTranslationJob(jobId)
    } catch (err) {
      setStartState(current => current.checking && current.jobId === jobId ? {
        ...current,
        cancelling: false,
        message: translationErrorMessage(err),
      } : current)
      return true
    }
  }, [])

  // An IPC cancellation can arrive before the native worker is admitted.
  useEffect(() => {
    if (!queuedCancel || !startState.checking || startState.progress?.jobId !== queuedCancel) return
    setQueuedCancel(null)
    void sendCancel(queuedCancel)
  }, [queuedCancel, sendCancel, startState.checking, startState.progress?.jobId])

  const onCancelTranslation = useCallback(async () => {
    const { jobId, checking, cancelling } = startState
    if (!jobId || !checking || cancelling) return
    setStartState(current => ({ ...current, cancelling: true, message: 'Cancelling translation job' }))
    if ((await sendCancel(jobId)) === false) setQueuedCancel(jobId)
  }, [sendCancel, startState])

  return {
    checkpoints,
    onDiscardCheckpoint,
    onDismissTranslationResult,
    capabilities,
    actionNotice,
    dismissActionNotice,
    exportingDocumentId,
    error,
    loading,
    modelInstallState,
    modelRemoveState,
    modelStatuses,
    showModelInstalledNotice,
    dismissModelInstalledNotice,
    startState,
    readerIsOriginal: reader !== null && reader.url === readerUrl && reader.draft === null,
    readerDraft: reader && reader.url === readerUrl ? reader.draft : null,
    translatedDocuments,
    onDeleteTranslatedDocument,
    onExportTranslatedDocument,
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
