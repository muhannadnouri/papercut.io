import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import i18n from '../../i18n'
import type { DocumentInfo } from '../../types/search'
import {
  isUploadedPdfDocumentUrl,
  type UploadedDocument,
} from '../../uploads/DocumentUploads'
import {
  getSavedAudiobooksForDocument,
  type SavedAudiobookRecord,
} from '../storage/AudiobookLibrary'
import {
  createAudiobookDownloadId,
  type AudiobookDownloadRecord,
} from '../storage/AudiobookDownloadQueue'
import {
  getAudioPreferences,
  saveAudioPreferences,
} from '../storage/audioPreferences'
import {
  getTtsModel,
  getTtsVoiceName,
  suggestTtsModel,
} from '../models'
import {
  formatDuration,
  formatStorageSize,
  formatTextPreprocessorLabel,
} from '../utils/format'
import {
  listNativeSavedAudiobooks,
  getNativeAudiobookStatus,
  type NativeAudiobookExportFormat,
  type NativeImportedAudiobookMetadata,
} from '../api/nativeTts'
import {
  DEFAULT_TTS_SPEED,
  SILMA_MODEL_ID,
  resolveSilmaNfeStep,
  type TextPreprocessorId,
  type TtsDtype,
  type TtsVoice,
  type TtsChunk,
} from '../types'
import {
  isUserUploadUrl,
  type UserUploadDocument,
} from '../storage/UserUploads'
import { logTtsDiagnostic } from '../diagnostics/TtsDiagnostics'
import { useAudiobookCache } from './useAudiobookCache'
import { usePlayAnywherePlayback } from '../playAnywhere/usePlayAnywherePlayback'
import { usePreparedTextTarget } from '../playAnywhere/usePreparedTextTarget'
import { useAudiobookDocument } from './useAudiobookDocument'
import { useAudiobookDownloadQueue } from './useAudiobookDownloadQueue'
import { useSavedAudiobookActions } from './useSavedAudiobookActions'
import { useTtsModelRuntime } from './useTtsModelRuntime'
import { useTtsPlayer } from './useTtsPlayer'
import { useAppConfirmation } from '../../components/AppDialog/useAppConfirmation'
import {
  nativeTtsErrorDetail,
  nativeTtsErrorMessage,
} from '../utils/errors'

function getAiAudioExportDescription(record: SavedAudiobookRecord): string {
  const description = i18n.t('tts.confirm.exportDescription')
  if (record.modelId !== SILMA_MODEL_ID) {
    return description
  }
  return description + i18n.t('tts.confirm.exportReferenceDescription')
}

function getAiAudioExportDisclosure(record: SavedAudiobookRecord): string {
  if (record.modelId === SILMA_MODEL_ID) {
    return i18n.t('tts.confirm.disclosureReference')
  }
  return i18n.t('tts.confirm.disclosureAi')
}

interface AudiobookManagerOptions {
  allDocuments: DocumentInfo[]
  docContent: string
  loadHtmlDocument: (url: string) => Promise<string>
  selectedDoc: string | null
  uploadedDocuments: UploadedDocument[]
  userUploads: UserUploadDocument[]
  onClearDocument: () => void
  onUserUploadsChanged: () => void
  onUploadedDocumentsChanged: () => void | Promise<void>
}

/** Coordinate saved versions with current narration; only confirmed save/restart actions replace audio. */
export function useAudiobookManager({
  allDocuments,
  docContent,
  loadHtmlDocument,
  selectedDoc,
  uploadedDocuments,
  userUploads,
  onClearDocument,
  onUserUploadsChanged,
  onUploadedDocumentsChanged,
}: AudiobookManagerOptions) {
  const [initialAudioPreferences] = useState(getAudioPreferences)
  const [ttsVoice, setTtsVoice] = useState<TtsVoice>(initialAudioPreferences.voice)
  const [ttsSpeed, setTtsSpeed] = useState(DEFAULT_TTS_SPEED)
  const [ttsPlaybackRate, setTtsPlaybackRate] = useState(initialAudioPreferences.playbackRate)
  const [ttsWordHighlightEnabled, setTtsWordHighlightEnabled] = useState(initialAudioPreferences.wordHighlightEnabled)
  const [ttsTextPreprocessor, setTtsTextPreprocessor] = useState<TextPreprocessorId>(initialAudioPreferences.textPreprocessor)
  const [silmaNfeStep, setSilmaNfeStep] = useState(() => resolveSilmaNfeStep(initialAudioPreferences))
  const ttsDtype: TtsDtype = initialAudioPreferences.dtype
  const [savedAudiobooks, setSavedAudiobooks] = useState<SavedAudiobookRecord[]>([])
  const savedAudiobookRead = useRef(0)
  const appliedAudiobookRead = useRef(0)
  const [audioSavedOnly, setAudioSavedOnly] = useState(initialAudioPreferences.audioSavedOnly)
  const { confirm: confirmAudiobookAction, dialog: confirmationDialog } = useAppConfirmation()
  const autoSelectedDocumentRef = useRef<string | null>(null)
  const preserveGeneratedSpeedOnOpenRef = useRef(false)
  const {
    state: ttsState,
    preload: preloadTts,
    playFromChunk: playTtsFromChunk,
    pause: pauseTts,
    resume: resumeTts,
    jumpToChunk: jumpTtsToChunk,
    skipBackward: skipTtsBackward,
    skipForward: skipTtsForward,
    stop: stopTts,
    commandSignal: ttsCommandSignal,
  } = useTtsPlayer(ttsPlaybackRate)
  const {
    defaultThreadCount: ttsDefaultThreadCount,
    downloads: voiceDownloads,
    maxThreadCount: ttsMaxThreadCount,
    modelId: ttsModelId,
    models: ttsModels,
    modelStatus: ttsModelStatus,
    modelStatusError,
    onThreadCountChange: handleThreadCountChange,
    probeSilmaSidecar: handleProbeSilmaSidecar,
    setModelId: setTtsModelId,
    silmaProbeRunning,
    threadCount: ttsThreadCount,
  } = useTtsModelRuntime({
    initialModelId: initialAudioPreferences.modelId,
    preload: preloadTts,
  })
  const restoreImportedAudiobookMetadata = useCallback((metadata: NativeImportedAudiobookMetadata) => {
    setTtsModelId(metadata.modelId)
    setTtsVoice(metadata.voice as TtsVoice)
    setTtsTextPreprocessor(metadata.textPreprocessor)
    setTtsSpeed(metadata.speed)
    setSilmaNfeStep(resolveSilmaNfeStep(metadata))
  }, [setTtsModelId])
  const {
    chunks: ttsSaveChunks,
    canonicalChunks: preparedChunks,
    getCanonicalChunks,
    getChunksForDocument: getAudiobookSaveChunksForDocument,
    getSelectedChunks: getSelectedAudiobookSaveChunks,
    importedHighlightStatus,
    getPdfSegments,
    reset: resetAudiobookDocument,
  } = useAudiobookDocument({
    docContent,
    loadHtmlDocument,
    modelId: ttsModelId,
    selectedDoc,
    pdfGeneration: uploadedDocuments.find(document => document.url === selectedDoc)?.ocrGeneration,
    onImportedMetadata: restoreImportedAudiobookMetadata,
  })
  const resolveTextTarget = usePreparedTextTarget({
    documentUrl: selectedDoc,
    docContent,
    modelId: ttsModelId,
    chunks: preparedChunks,
    getChunks: getCanonicalChunks,
    getPdfSegments,
  })
  const selectedTtsModel = getTtsModel(ttsModels, ttsModelId)
  const {
    state: selectedAudiobookState,
    check: checkSelectedAudiobook,
    reset: resetSelectedAudiobookState,
  } = useAudiobookCache()

  const savedAudiobookDocumentUrls = useMemo(
    () => new Set(savedAudiobooks.map((record) => record.documentUrl)),
    [savedAudiobooks],
  )

  const getDocumentTitle = useCallback((url: string): string => {
    return uploadedDocuments.find((doc) => doc.url === url)?.title
      ?? userUploads.find((doc) => doc.url === url)?.title
      ?? allDocuments.find((doc) => doc.url === url)?.title
      ?? decodeURIComponent(url.split('/').pop() ?? url)
  }, [allDocuments, uploadedDocuments, userUploads])

  const playbackTitle = selectedDoc ? getDocumentTitle(selectedDoc) : undefined
  const playbackOptions = useMemo(() => ({
    modelId: ttsModelId,
    textPreprocessor: ttsTextPreprocessor,
    voice: ttsVoice,
    speed: ttsSpeed,
    dtype: ttsDtype,
    threadCount: ttsThreadCount,
    silmaNfeStep,
    documentUrl: selectedDoc ?? undefined,
    title: playbackTitle,
  }), [ttsModelId, ttsTextPreprocessor, ttsVoice, ttsSpeed, ttsDtype, ttsThreadCount, silmaNfeStep, selectedDoc, playbackTitle])
  /** Registry refreshes keep notices for the same save, but a new generation must be checked afresh. */
  const refreshSavedAudiobooks = useCallback(async ({ throwOnError = false }: { throwOnError?: boolean } = {}) => {
    const request = ++savedAudiobookRead.current
    try {
      const records = await listNativeSavedAudiobooks()
      if (request !== savedAudiobookRead.current) {
        // Starting a newer read is not evidence that it applied its inventory.
        if (throwOnError && appliedAudiobookRead.current < request) {
          throw new Error('Saved audiobook refresh was superseded before reconciliation')
        }
        return
      }
      setSavedAudiobooks(previous => records.map(record => ({
        ...record,
        requiresRegeneration: previous.find(old => old.id === record.id && old.savedAt === record.savedAt)?.requiresRegeneration,
      })))
      appliedAudiobookRead.current = request
    } catch (err) {
      if (request !== savedAudiobookRead.current) {
        if (throwOnError && appliedAudiobookRead.current < request) {
          throw err
        }
        return
      }
      logTtsDiagnostic('[tts-native] saved audiobook registry failed', {
        error: nativeTtsErrorDetail(err),
      }, 'warn')
      if (throwOnError) {
        throw err
      }
    }
  }, [])

  const refreshAfterAudiobookAction = useCallback(
    () => refreshSavedAudiobooks({ throwOnError: true }),
    [refreshSavedAudiobooks],
  )

  const {
    actionBusy: audiobookActionBusy,
    actionMessage: audiobookActionMessage,
    deleteState: audiobookDelete,
    deleteSaved: deleteSavedAudiobook,
    dismissNotice: dismissAudiobookNotice,
    exportSaved: exportSavedAudiobook,
    exportState: audiobookExport,
    importSaved: importSavedAudiobook,
    importState: audiobookImport,
    noticeState: audiobookNotice,
  } = useSavedAudiobookActions({
    refreshSavedAudiobooks: refreshAfterAudiobookAction,
    onUserUploadsChanged,
    onUploadedDocumentsChanged,
  })

  const {
    activeDownload: audiobookDownload,
    downloads: audiobookDownloads,
    state: downloadAudiobookState,
    start: startAudiobookSave,
    cancel: handleCancelAudiobookSave,
    remove: removeQueuedAudiobookDownload,
    invalidateCompleted: invalidateCompletedAudiobookDownload,
  } = useAudiobookDownloadQueue({
    threadCount: ttsThreadCount,
    onCompleted: refreshSavedAudiobooks,
  })

  const selectedAudiobookId = selectedDoc
    ? createAudiobookDownloadId(selectedDoc, {
      modelId: ttsModelId,
      textPreprocessor: ttsTextPreprocessor,
      voice: ttsVoice,
      speed: ttsSpeed,
      dtype: ttsDtype,
      silmaNfeStep,
    })
    : null
  const selectedDocumentSavedAudiobooks = selectedDoc
    ? getSavedAudiobooksForDocument(savedAudiobooks, selectedDoc).sort((a, b) => b.savedAt - a.savedAt)
    : []
  const selectedSavedAt = selectedDocumentSavedAudiobooks.find(record => record.id === selectedAudiobookId)?.savedAt

  useEffect(() => {
    if (!selectedAudiobookId || selectedAudiobookState.checkedAudiobookId !== selectedAudiobookId ||
      !['saved', 'regeneration-required'].includes(selectedAudiobookState.status)) {
      return
    }
    // Cache checks belong to the current setup; other versions are checked when opened or exported.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setSavedAudiobooks(records => records.map(record => record.id === selectedAudiobookId
      ? {
        ...record,
        requiresRegeneration: selectedAudiobookState.status === 'regeneration-required',
      }
      : record))
  }, [selectedAudiobookId, selectedAudiobookState.checkedAudiobookId, selectedAudiobookState.status])

  /** Check only requested PDFs, using that version's model/chunk profile; do not rebuild the whole library. */
  const checkPdfRegeneration = useCallback(async (record: SavedAudiobookRecord | AudiobookDownloadRecord, chunks: TtsChunk[]) => {
    if (!isUploadedPdfDocumentUrl(record.documentUrl)) {
      return false
    }
    const status = await getNativeAudiobookStatus(record.documentUrl, chunks, {
      ...record,
      dtype: record.dtype as TtsDtype,
    })
    setSavedAudiobooks(records => records.map(item => item.id === record.id && (!('savedAt' in record) || item.savedAt === record.savedAt)
      ? {
        ...item,
        requiresRegeneration: Boolean(status.requiresRegeneration),
      } : item))
    return Boolean(status.requiresRegeneration)
  }, [])
  const activeDownloadId = audiobookDownload
    ? createAudiobookDownloadId(audiobookDownload.url, {
      modelId: audiobookDownload.modelId,
      textPreprocessor: audiobookDownload.textPreprocessor,
      voice: audiobookDownload.voice,
      speed: audiobookDownload.speed,
      dtype: audiobookDownload.dtype,
      silmaNfeStep: audiobookDownload.silmaNfeStep,
    })
    : null
  const downloadIsForSelectedDoc = Boolean(selectedAudiobookId && activeDownloadId === selectedAudiobookId)
  const activeDownloadIsRunning = downloadAudiobookState.status === 'checking' ||
    downloadAudiobookState.status === 'saving'
  // A finished save can precede the independent cache recheck; UI and dispatch must agree on readiness.
  const audioControlsAudiobookState = downloadIsForSelectedDoc && downloadAudiobookState.status !== 'idle'
    ? downloadAudiobookState
    : selectedAudiobookState

  // Player commands supersede pending targets; option/document/readiness changes dispose the scope.
  const { playFromHere, playFromBeginning: handleReadDocument } = usePlayAnywherePlayback({
    complete: audioControlsAudiobookState.complete,
    options: playbackOptions,
    resolve: resolveTextTarget,
    getChunks: getCanonicalChunks,
    play: playTtsFromChunk,
    commandSignal: ttsCommandSignal,
  })

  useEffect(() => {
    // Native manifests are the completed-audio registry; WebView storage is not durable enough.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void refreshSavedAudiobooks()
    return () => {
      savedAudiobookRead.current += 1
    }
  }, [refreshSavedAudiobooks])

  useEffect(() => {
    if (!selectedDoc || !ttsSaveChunks || autoSelectedDocumentRef.current === selectedDoc) {
      return
    }
    autoSelectedDocumentRef.current = selectedDoc
    if (isUserUploadUrl(selectedDoc)) {
      return
    }

    const alreadySavedWithCurrentSettings = savedAudiobooks.some((record) =>
      record.documentUrl === selectedDoc &&
      record.modelId === ttsModelId &&
      record.textPreprocessor === ttsTextPreprocessor &&
      record.voice === ttsVoice &&
      record.speed === ttsSpeed &&
      record.dtype === ttsDtype,
    )
    if (alreadySavedWithCurrentSettings) {
      return
    }
    const suggested = suggestTtsModel(ttsModels, ttsSaveChunks, ttsModelId)
    if (suggested && suggested.id !== ttsModelId) {
      // One-time per-document language suggestion; user changes remain authoritative afterward.
      setTtsModelId(suggested.id)
      // eslint-disable-next-line react-hooks/set-state-in-effect
      setTtsVoice(suggested.defaultVoice)
      setTtsTextPreprocessor(suggested.defaultTextPreprocessor)
    }
  }, [savedAudiobooks, selectedDoc, setTtsModelId, ttsDtype, ttsModelId, ttsModels, ttsSaveChunks, ttsSpeed, ttsTextPreprocessor, ttsVoice])

  useEffect(() => {
    if (!selectedDoc || !ttsSaveChunks) {
      return
    }

    // Recheck a new manifest generation even when its document and Audio Setup are unchanged.
    checkSelectedAudiobook(ttsSaveChunks, {
      modelId: ttsModelId,
      textPreprocessor: ttsTextPreprocessor,
      voice: ttsVoice,
      speed: ttsSpeed,
      dtype: ttsDtype,
      threadCount: ttsThreadCount,
      silmaNfeStep,
      documentUrl: selectedDoc,
      title: getDocumentTitle(selectedDoc),
    })
  }, [checkSelectedAudiobook, getDocumentTitle, selectedDoc, selectedSavedAt, silmaNfeStep, ttsDtype, ttsModelId, ttsSaveChunks, ttsSpeed, ttsTextPreprocessor, ttsThreadCount, ttsVoice])

  useEffect(() => {
    saveAudioPreferences({
      modelId: ttsModelId,
      voice: ttsVoice,
      textPreprocessor: ttsTextPreprocessor,
      silmaNfeStep,
    })
  }, [silmaNfeStep, ttsModelId, ttsTextPreprocessor, ttsVoice])

  useEffect(() => {
    saveAudioPreferences({ playbackRate: ttsPlaybackRate })
  }, [ttsPlaybackRate])

  useEffect(() => {
    saveAudioPreferences({ wordHighlightEnabled: ttsWordHighlightEnabled })
  }, [ttsWordHighlightEnabled])

  useEffect(() => {
    saveAudioPreferences({ audioSavedOnly })
  }, [audioSavedOnly])

  useEffect(() => {
    if (!selectedDoc) {
      return
    }
    const timeout = window.setTimeout(() => preloadTts(), 250)
    return () => window.clearTimeout(timeout)
  }, [preloadTts, selectedDoc])

  const prepareDocumentOpen = useCallback(() => {
    if (preserveGeneratedSpeedOnOpenRef.current) {
      preserveGeneratedSpeedOnOpenRef.current = false
    } else {
      setTtsSpeed(DEFAULT_TTS_SPEED)
    }
    resetAudiobookDocument()
    resetSelectedAudiobookState()
  }, [resetAudiobookDocument, resetSelectedAudiobookState])

  const closeDocumentAudio = useCallback(() => {
    stopTts()
    resetAudiobookDocument()
  }, [resetAudiobookDocument, stopTts])

  const handleModelChange = useCallback((modelId: string) => {
    const model = getTtsModel(ttsModels, modelId)
    stopTts()
    resetSelectedAudiobookState()
    setTtsModelId(model.id)
    setTtsVoice(model.defaultVoice)
    setTtsTextPreprocessor(model.defaultTextPreprocessor)
  }, [resetSelectedAudiobookState, setTtsModelId, stopTts, ttsModels])

  /** Bind consent to fresh 1x destination status; a selected legacy-speed book can have a different saved identity. */
  const handleSaveAudiobook = useCallback(async () => {
    if (!selectedDoc) {
      return
    }
    const title = getDocumentTitle(selectedDoc)
    const chunks = await getSelectedAudiobookSaveChunks()
    const speakableChunks = chunks.filter((chunk) => chunk.text.trim())
    if (speakableChunks.length === 0) {
      await confirmAudiobookAction({
        title: i18n.t('tts.confirm.nothingTitle'),
        description: i18n.t('tts.confirm.nothingDescription'),
        confirmLabel: i18n.t('tts.confirm.ok'),
        cancelLabel: null,
      })
      return
    }

    const textPreprocessorName = formatTextPreprocessorLabel(
      i18n.t,
      ttsTextPreprocessor,
      selectedTtsModel.textPreprocessors.find((item) => item.id === ttsTextPreprocessor)?.name,
    )
    let status: Awaited<ReturnType<typeof getNativeAudiobookStatus>>
    try {
      // Read immediately before consent, using the new save's identity (always 1x).
      status = await getNativeAudiobookStatus(selectedDoc, chunks, {
        modelId: ttsModelId,
        textPreprocessor: ttsTextPreprocessor,
        voice: ttsVoice,
        speed: DEFAULT_TTS_SPEED,
        silmaNfeStep,
        dtype: ttsDtype,
      })
    } catch (error) {
      await confirmAudiobookAction({
        title: i18n.t('tts.confirm.saveTitle'),
        description: nativeTtsErrorMessage(error),
        confirmLabel: i18n.t('tts.confirm.ok'),
        cancelLabel: null,
      })
      return
    }
    const needsEngineRestart = status.regenerationReason === 'synthesis'
    const saveDescription = needsEngineRestart
      ? i18n.t('tts.confirm.restartDescription', { speed: DEFAULT_TTS_SPEED })
      : status.requiresRegeneration || selectedAudiobookState.status === 'regeneration-required'
        ? i18n.t('tts.confirm.pdfRegenerationDescription', { speed: DEFAULT_TTS_SPEED })
        : i18n.t('tts.confirm.saveDescription')
    const confirmed = await confirmAudiobookAction({
      title: i18n.t('tts.confirm.saveTitle'),
      description: saveDescription,
      details: [
        {
          label: i18n.t('tts.confirm.document'),
          value: title,
        },
        {
          label: i18n.t('tts.confirm.model'),
          value: selectedTtsModel.name,
        },
        {
          label: i18n.t('tts.confirm.voice'),
          value: getTtsVoiceName(ttsModels, ttsModelId, ttsVoice),
        },
        {
          label: i18n.t('tts.confirm.processing'),
          value: textPreprocessorName,
        },
        {
          label: i18n.t('tts.confirm.threads'),
          value: ttsThreadCount,
        },
        ...(selectedTtsModel.family === 'silma-f5'
          ? [{
            label: i18n.t('tts.confirm.silmaQuality'),
            value: 'NFE ' + silmaNfeStep,
          }]
          : []),
        {
          label: i18n.t('tts.confirm.chunks'),
          value: speakableChunks.length,
        },
      ],
      confirmLabel: i18n.t(needsEngineRestart ? 'tts.confirm.restartSaving' : 'tts.confirm.startSaving'),
    })
    if (!confirmed) {
      return
    }

    // New saves are fixed at 1x; selection must follow that identity, including after opening legacy audio.
    setTtsSpeed(DEFAULT_TTS_SPEED)
    startAudiobookSave({
      documentUrl: selectedDoc,
      title,
      modelId: ttsModelId,
      textPreprocessor: ttsTextPreprocessor,
      chunks,
      voice: ttsVoice,
      speed: DEFAULT_TTS_SPEED,
      silmaNfeStep,
      dtype: ttsDtype,
      restartGenerationToken: status.requiresRegeneration ? status.restartGenerationToken ?? undefined : undefined,
    })
  }, [confirmAudiobookAction, getDocumentTitle, getSelectedAudiobookSaveChunks, selectedDoc, selectedAudiobookState.status, selectedTtsModel.family, selectedTtsModel.name, selectedTtsModel.textPreprocessors, silmaNfeStep, startAudiobookSave, ttsDtype, ttsModelId, ttsModels, ttsTextPreprocessor, ttsThreadCount, ttsVoice])

  /** Restored jobs keep their saved speed/settings but must obtain fresh, generation-bound restart consent. */
  const handleResumeAudiobookDownload = useCallback(async (record: AudiobookDownloadRecord) => {
    let chunks: TtsChunk[]
    let restartGenerationToken: string | undefined
    try {
      chunks = await getAudiobookSaveChunksForDocument(record.documentUrl, record.modelId)
      const status = await getNativeAudiobookStatus(record.documentUrl, chunks, {
        ...record,
        dtype: record.dtype as TtsDtype,
      })
      if (status.requiresRegeneration) {
        const confirmed = await confirmAudiobookAction({
          title: i18n.t('tts.confirm.saveTitle'),
          description: i18n.t(status.regenerationReason === 'synthesis'
            ? 'tts.confirm.restartDescription'
            : 'tts.confirm.pdfRegenerationDescription', { speed: record.speed }),
          confirmLabel: i18n.t(status.regenerationReason === 'synthesis' ? 'tts.confirm.restartSaving' : 'tts.confirm.startSaving'),
        })
        if (!confirmed) {
          return
        }
        restartGenerationToken = status.restartGenerationToken ?? undefined
      }
    } catch (error) {
      await confirmAudiobookAction({
        title: i18n.t('tts.confirm.saveTitle'),
        description: nativeTtsErrorMessage(error),
        confirmLabel: i18n.t('tts.confirm.ok'),
        cancelLabel: null,
      })
      return
    }
    startAudiobookSave({
      documentUrl: record.documentUrl,
      title: record.title,
      chunks,
      modelId: record.modelId,
      textPreprocessor: record.textPreprocessor,
      voice: record.voice,
      speed: record.speed,
      silmaNfeStep: record.silmaNfeStep,
      dtype: record.dtype,
      restartGenerationToken,
    })
  }, [confirmAudiobookAction, getAudiobookSaveChunksForDocument, startAudiobookSave])

  const handleRemoveAudiobookDownload = useCallback(async (id: string) => {
    const record = audiobookDownloads.find((item) => item.id === id)
    if (!record) {
      return
    }

    const progress = record.totalChunks > 0
      ? i18n.t('tts.controls.chunkProgress', {
        current: record.cachedChunks,
        total: record.totalChunks,
      })
      : null
    const duration = record.audioDurationSec ? formatDuration(record.audioDurationSec) : null
    const storage = formatStorageSize(record.wavBytes)
    const confirmed = await confirmAudiobookAction({
      title: i18n.t('tts.confirm.removeJobTitle'),
      description: i18n.t('tts.confirm.removeJobDescription'),
      details: [
        {
          label: i18n.t('tts.confirm.title'),
          value: record.title,
        },
        ...(progress ? [{
          label: i18n.t('tts.confirm.progress'),
          value: progress,
        }] : []),
        ...(duration ? [{
          label: i18n.t('tts.confirm.duration'),
          value: duration,
        }] : []),
        ...(storage ? [{
          label: i18n.t('tts.confirm.storage'),
          value: storage,
        }] : []),
      ],
      confirmLabel: i18n.t('tts.confirm.removeJob'),
      tone: 'danger',
    })
    if (!confirmed) {
      return
    }

    removeQueuedAudiobookDownload(id)
  }, [audiobookDownloads, confirmAudiobookAction, removeQueuedAudiobookDownload])

  /** Export must use the current PDF projection or explain regeneration before requesting any WAVs. */
  const handleExportSavedAudiobook = useCallback(async (record: SavedAudiobookRecord, exportFormat: NativeAudiobookExportFormat) => {
    const confirmed = await confirmAudiobookAction({
      title: i18n.t('tts.confirm.exportTitle'),
      description: getAiAudioExportDescription(record),
      details: [
        {
          label: i18n.t('tts.confirm.title'),
          value: record.title,
        },
        {
          label: i18n.t('tts.confirm.voice'),
          value: getTtsVoiceName(ttsModels, record.modelId, record.voice),
        },
        {
          label: i18n.t('tts.confirm.format'),
          value: exportFormat === 'wav' ? 'WAV' : i18n.t('tts.audiobooks.exportBundle'),
        },
        {
          label: i18n.t('tts.confirm.disclosure'),
          value: getAiAudioExportDisclosure(record),
        },
      ],
      confirmLabel: i18n.t('tts.audiobooks.export'),
    })
    if (!confirmed) {
      return
    }

    await exportSavedAudiobook(record, exportFormat, async () => {
      const chunks = await getAudiobookSaveChunksForDocument(record.documentUrl, record.modelId)
      if (await checkPdfRegeneration(record, chunks)) {
        throw new Error(i18n.t('tts.status.pdfRegenerationRequired'))
      }
      const sourceHtml = exportFormat === 'bundle' && !isUploadedPdfDocumentUrl(record.documentUrl)
        ? await loadHtmlDocument(record.documentUrl)
        : undefined
      return {
        chunks,
        sourceHtml,
      }
    })
  }, [checkPdfRegeneration, confirmAudiobookAction, exportSavedAudiobook, getAudiobookSaveChunksForDocument, loadHtmlDocument, ttsModels])

  const handleDeleteSavedAudiobook = useCallback(async (record: SavedAudiobookRecord) => {
    const deleteUserUpload = isUserUploadUrl(record.documentUrl)
    const duration = record.audioDurationSec ? formatDuration(record.audioDurationSec) : null
    const storage = formatStorageSize(record.wavBytes)
    const confirmed = await confirmAudiobookAction({
      title: deleteUserUpload ? i18n.t('tts.confirm.deleteImportTitle') : i18n.t('tts.confirm.deleteTitle'),
      description: deleteUserUpload
        ? i18n.t('tts.confirm.deleteImportDescription')
        : i18n.t('tts.confirm.deleteDescription'),
      details: [
        {
          label: i18n.t('tts.confirm.title'),
          value: record.title,
        },
        ...(duration ? [{
          label: i18n.t('tts.confirm.duration'),
          value: duration,
        }] : []),
        ...(storage ? [{
          label: i18n.t('tts.confirm.storage'),
          value: storage,
        }] : []),
      ],
      confirmLabel: i18n.t('tts.confirm.deleteAudiobook'),
      tone: 'danger',
    })
    if (!confirmed) {
      return
    }

    await deleteSavedAudiobook(record, (deletedUserUpload) => {
      savedAudiobookRead.current += 1
      setSavedAudiobooks(records => records.filter(item => item.id !== record.id || item.savedAt !== record.savedAt))
      invalidateCompletedAudiobookDownload(record.id)
      if (selectedDoc === record.documentUrl) {
        stopTts()
        resetSelectedAudiobookState()
        if (deletedUserUpload) {
          onClearDocument()
          resetAudiobookDocument()
        }
      }
    })
  }, [confirmAudiobookAction, deleteSavedAudiobook, invalidateCompletedAudiobookDownload, onClearDocument, resetAudiobookDocument, resetSelectedAudiobookState, selectedDoc, stopTts])

  const importAudiobook = useCallback(async (
    openDocument: ((url: string) => Promise<void>) | undefined,
    source?: string,
  ) => {
    await importSavedAudiobook(openDocument, (result) => {
      if (!openDocument) {
        return
      }
      autoSelectedDocumentRef.current = result.documentUrl
      preserveGeneratedSpeedOnOpenRef.current = true
      setTtsModelId(result.modelId)
      setTtsVoice(result.voice as TtsVoice)
      setTtsTextPreprocessor(result.textPreprocessor)
      setTtsSpeed(result.speed)
      setSilmaNfeStep(resolveSilmaNfeStep({ silmaNfeStep: result.silmaNfeStep }))
    }, source)
  }, [importSavedAudiobook, setTtsModelId])

  const selectSavedAudiobook = useCallback((record: SavedAudiobookRecord) => {
    autoSelectedDocumentRef.current = record.documentUrl
    stopTts()
    resetSelectedAudiobookState()
    setTtsModelId(record.modelId)
    setTtsVoice(record.voice as TtsVoice)
    setTtsTextPreprocessor(record.textPreprocessor)
    setTtsSpeed(record.speed)
    setSilmaNfeStep(resolveSilmaNfeStep(record))
  }, [resetSelectedAudiobookState, setTtsModelId, stopTts])

  const openSavedAudiobook = useCallback(async (record: SavedAudiobookRecord, openDocument: (url: string) => Promise<void>) => {
    preserveGeneratedSpeedOnOpenRef.current = true
    selectSavedAudiobook(record)
    await openDocument(record.documentUrl)
  }, [selectSavedAudiobook])

  const includeDocumentInList = useCallback((doc: DocumentInfo) => (
    !audioSavedOnly || savedAudiobookDocumentUrls.has(doc.url)
  ), [audioSavedOnly, savedAudiobookDocumentUrls])

  const ttsIsNavigable = ttsState.status === 'playing' ||
    ttsState.status === 'loading' ||
    ttsState.status === 'paused'
  const ttsCurrentChunkIndex = ttsState.pendingChunkIndex ?? ttsState.currentChunkIndex ?? ttsState.chunksPlayed
  const ttsCanSkipBackward = ttsIsNavigable && ttsCurrentChunkIndex > 0
  const ttsCanSkipForward = ttsIsNavigable &&
    ttsState.chunksTotal > 0 &&
    ttsCurrentChunkIndex < ttsState.chunksTotal - 1
  const isDifferentAudiobookSaving = Boolean(
    activeDownloadId &&
    activeDownloadId !== selectedAudiobookId &&
    activeDownloadIsRunning,
  )
  const canSaveAudiobook = Boolean(ttsModelStatus?.installed && ttsModelStatus.runtimeInstalled && !ttsModelStatus.installing) &&
    audioControlsAudiobookState.status !== 'checking' &&
    !isDifferentAudiobookSaving
  const modelSetupLabel = !ttsModelStatus
    ? null
    : !ttsModelStatus.installed
      ? i18n.t('tts.controls.modelRequired')
      : ttsModelStatus.runtimeInstalled
        ? null
        : i18n.t('tts.setup.runtimeMissing')
  const isSavingAudiobook = activeDownloadIsRunning
  const activeDownloadTitle = audiobookDownload?.title ?? i18n.t('tts.audiobooks.defaultTitle')
  const queuedAudiobookDownloads = audiobookDownloads.filter((record) => (
    !(activeDownloadIsRunning && activeDownloadId === record.id)
  ))
  const visibleSavedAudiobooks = savedAudiobooks.slice().sort((a, b) => b.savedAt - a.savedAt)
  const importedHighlightPreparing = Boolean(
    selectedDoc &&
    isUserUploadUrl(selectedDoc) &&
    importedHighlightStatus === 'preparing' &&
    ttsIsNavigable &&
    ttsState.chunksTotal > 0,
  )
  const ttsHighlightChunks = ttsSaveChunks && ttsSaveChunks.length === ttsState.chunks.length
    ? ttsSaveChunks
    : ttsState.chunks
  return {
    audiobookActionBusy,
    audiobookActionMessage,
    preparedChunks,
    resolveTextTarget,
    playFromHere,
    commandSignal: ttsCommandSignal,
    playFromBeginning: handleReadDocument,
    audioControlsProps: {
      audiobookState: audioControlsAudiobookState,
      canPlayAudiobook: audioControlsAudiobookState.complete,
      canSaveAudiobook,
      canSkipBackward: ttsCanSkipBackward,
      canSkipForward: ttsCanSkipForward,
      modelSetupLabel,
      saveInProgress: downloadIsForSelectedDoc && activeDownloadIsRunning,
      onCancelSave: handleCancelAudiobookSave,
      onPause: pauseTts,
      onRead: () => {
        void handleReadDocument()
      },
      onResume: resumeTts,
      onSelectSavedAudiobook: selectSavedAudiobook,
      onJumpToChunk: (index: number) => jumpTtsToChunk(index),
      onSave: handleSaveAudiobook,
      onSkipBackward: skipTtsBackward,
      onSkipForward: skipTtsForward,
      onStop: stopTts,
      onPlaybackRateChange: setTtsPlaybackRate,
      onWordHighlightEnabledChange: setTtsWordHighlightEnabled,
      playbackDurationSec: audioControlsAudiobookState.audioDurationSec,
      playbackNotice: importedHighlightPreparing ? i18n.t('tts.status.preparingHighlights') : undefined,
      playbackRate: ttsPlaybackRate,
      savedAudiobooks: selectedDocumentSavedAudiobooks,
      selectedAudiobookId,
      ttsState,
      wordHighlightEnabled: ttsWordHighlightEnabled,
    },
    voiceDownloadsProps: {
      ...voiceDownloads,
      inUseModelIds: [
        ...(activeDownloadIsRunning && audiobookDownload ? [audiobookDownload.modelId] : []),
        ...(ttsIsNavigable || silmaProbeRunning ? [ttsModelId] : []),
      ],
    },
    audioSetupProps: {
      appliedThreadCount: downloadAudiobookState.appliedThreadCount,
      defaultThreadCount: ttsDefaultThreadCount,
      maxThreadCount: ttsMaxThreadCount,
      modelId: ttsModelId,
      models: ttsModels,
      modelStatus: ttsModelStatus,
      modelStatusError,
      onModelChange: handleModelChange,
      onProbeSilmaSidecar: handleProbeSilmaSidecar,
      onPreviewStart: stopTts,
      onSilmaNfeStepChange: (nfeStep: number) => setSilmaNfeStep(resolveSilmaNfeStep({ silmaNfeStep: nfeStep })),
      onTextPreprocessorChange: setTtsTextPreprocessor,
      onThreadCountChange: handleThreadCountChange,
      onVoiceChange: setTtsVoice,
      textPreprocessor: ttsTextPreprocessor,
      textPreprocessors: selectedTtsModel.textPreprocessors,
      silmaProbeRunning,
      silmaNfeStep,
      threadCount: ttsThreadCount,
      voice: ttsVoice,
      voices: selectedTtsModel.voices,
    },
    audiobookImport,
    audiobookNotice,
    dismissAudiobookNotice,
    audioSavedOnly,
    closeDocumentAudio,
    confirmationDialog,
    audiobooksPanelProps: {
      activeDownload: audiobookDownload,
      activeDownloadTitle,
      deleteState: audiobookDelete,
      downloadState: downloadAudiobookState,
      exportState: audiobookExport,
      isSaving: isSavingAudiobook,
      queuedDownloads: queuedAudiobookDownloads,
      savedAudiobooks: visibleSavedAudiobooks,
      onCancelSave: handleCancelAudiobookSave,
      onDeleteSaved: handleDeleteSavedAudiobook,
      onExportSaved: handleExportSavedAudiobook,
      onRemoveQueued: handleRemoveAudiobookDownload,
      onResumeQueued: handleResumeAudiobookDownload,
    },
    hasFloatingAudioControls: ttsIsNavigable,
    importAudiobook,
    includeDocumentInList,
    openSavedAudiobook,
    prepareDocumentOpen,
    refreshSavedAudiobooks,
    savedAudiobookDocumentUrls,
    setAudioSavedOnly,
    ttsHighlight: {
      enabled: Boolean(ttsState.currentText),
      currentChunkIndex: ttsState.currentChunkIndex,
      currentChunkTime: ttsState.currentChunkTime,
      currentChunkDuration: ttsState.currentChunkDuration,
      isPlaying: ttsState.status === 'playing',
      wordHighlightEnabled: ttsWordHighlightEnabled,
      chunks: ttsHighlightChunks,
      allowDomFallback: Boolean(selectedDoc && isUserUploadUrl(selectedDoc)),
    },
  }
}
