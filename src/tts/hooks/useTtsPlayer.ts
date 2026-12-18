import {
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import i18n from '../../i18n'
import {
  getNativeSavedAudiobookChunk,
  getNativeTtsCapabilities,
  prepareNativeAudiobookPlayback,
  type NativeAudiobookPlayback,
  resetNativeTtsCapabilities,
} from '../api/nativeTts'
import {
  logTtsDiagnostic,
  summarizeTtsCapabilities,
} from '../diagnostics/TtsDiagnostics'
import {
  nativeMobileAudio,
  type NativeAudioState,
  type RemoteAudio,
} from '../playback/nativeMobileAudio'
// cast: the TV is the other remote output; see docs/chromecast-casting.md.
import { castAudio } from '../../cast/castAudio'
import {
  isCasting,
  onCastChange,
} from '../../cast/useCastSession'
import { BrowserAudioCache } from '../playback/browserAudioCache'
import {
  DEFAULT_PLAYBACK_RATE,
  chunkSeekSeconds,
  findPlaybackChunk,
  isNativeMobilePlatform,
  isTransientPlaybackInterruption,
  normalizePlaybackRate,
  playbackMatchesChunks,
  samePlaybackOptions,
  textPreview,
} from '../playback/playbackState'
import type {
  TtsOptions,
  TtsChunk,
} from '../types'
import {
  nativeTtsErrorDetail,
  nativeTtsErrorMessage,
} from '../utils/errors'

type TtsStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'error'

/** How a dispatched start ended: acknowledged by Play, replaced by a later command, or failed. */
export type PlaybackStart = 'started' | 'superseded' | 'failed'

interface PreloadTarget {
  anchorIndex: number
  jobId: number
  navigationIntent: number
}

export interface TtsChunkSummary {
  index: number
  chunkId: string
  textPreview: string
}

export interface TtsPlayerState {
  status: TtsStatus
  message: string
  progress?: number
  chunksGenerated: number
  chunksPlayed: number
  chunksTotal: number
  currentText: string
  currentChunkIndex: number | null
  pendingChunkIndex: number | null
  currentChunkId: string | null
  currentChunkProgress: number
  currentChunkTime: number
  currentChunkDuration: number
  chunkSummaries: TtsChunkSummary[]
  chunks: TtsChunk[]
}

const MOBILE_PROGRESS_UPDATE_MS = 250
const EMPTY_PLAYBACK_STATE = {
  currentText: '',
  currentChunkIndex: null,
  pendingChunkIndex: null,
  currentChunkId: null,
  currentChunkProgress: 0,
  currentChunkTime: 0,
  currentChunkDuration: 0,
} satisfies Pick<
  TtsPlayerState,
  | 'currentText'
  | 'currentChunkIndex'
  | 'pendingChunkIndex'
  | 'currentChunkId'
  | 'currentChunkProgress'
  | 'currentChunkTime'
  | 'currentChunkDuration'
>

/**
 * The remote output a playback drives: the TV while that playback is cast, else
 * the mobile platform player. Chosen once per playback (`speak`), so a command
 * never reaches the other output halfway through.
 */
function remote(castMode: { current: boolean }): RemoteAudio {
  return castMode.current ? castAudio : nativeMobileAudio
}

/**
 * Remote playback keeps polling while the window is hidden only when casting: a
 * phone's platform player reports again on return, but the TV needs its text
 * windows answered whether or not this window is visible.
 */
function backgrounded(castMode: { current: boolean }): boolean {
  return !castMode.current && document.visibilityState !== 'visible'
}

export function useTtsPlayer(playbackRate = DEFAULT_PLAYBACK_RATE) {
  const [state, setState] = useState<TtsPlayerState>({
    status: 'idle',
    message: '',
    chunksGenerated: 0,
    chunksPlayed: 0,
    chunksTotal: 0,
    ...EMPTY_PLAYBACK_STATE,
    chunkSummaries: [],
    chunks: [],
  })

  const audioRef = useRef<HTMLAudioElement | null>(null)
  const browserAudioCacheRef = useRef(new BrowserAudioCache())
  const chunksRef = useRef<TtsChunk[]>([])
  const sourceChunksRef = useRef<readonly TtsChunk[]>([])
  const startingRef = useRef(false)
  const mobileSkipDeltaRef = useRef(0)
  const mobileQueuedPlayRef = useRef(false)
  const optionsRef = useRef<TtsOptions | null>(null)
  const jobIdRef = useRef(0)
  const nextPlayIndexRef = useRef(0)
  const currentPlayingIndexRef = useRef<number | null>(null)
  const totalChunksRef = useRef(0)
  const pausedRef = useRef(false)
  const playingRef = useRef(false)
  const playbackAttemptRef = useRef(0)
  const navigationIntentRef = useRef(0)
  const navigationInFlightRef = useRef(false)
  const navigationFrameRef = useRef<number | null>(null)
  const queuedTargetIndexRef = useRef<number | null>(null)
  const pendingTargetIndexRef = useRef<number | null>(null)
  const preloadTargetRef = useRef<PreloadTarget | null>(null)
  const preloadInFlightRef = useRef(false)
  const mobileModeRef = useRef(false)
  // cast: true when the current remote playback goes to the TV (see `remote`).
  const castModeRef = useRef(false)
  const nativeMobilePlatformRef = useRef(false)
  const mobilePlaybackRef = useRef<NativeAudiobookPlayback | null>(null)
  const mobileQueuedIndexRef = useRef<number | null>(null)
  const mobilePendingIndexRef = useRef<number | null>(null)
  const mobileNavigationInFlightRef = useRef(false)
  const mobileNavigationFrameRef = useRef<number | null>(null)
  const mobilePollTimerRef = useRef<number | null>(null)
  const mobilePollGenerationRef = useRef(0)
  const mobileForegroundReadyRef = useRef(false)
  const mobileForegroundSyncRef = useRef<Promise<void> | null>(null)
  const nativeAudioInitializedRef = useRef(false)
  const playbackRateRef = useRef(playbackRate)
  // One book can span several commands, seeks and audio starts. The command
  // signal settles a caller when its intent is superseded. The job ID fences
  // book and chunk data, navigation intent fences seek work, and the playback
  // attempt fences individual HTMLAudio starts. Remote polling has its own
  // lifetime because visibility can pause it without ending the book.
  const commandRef = useRef(new AbortController())
  const startRef = useRef<{ signal: AbortSignal;
    settle: (start: PlaybackStart) => void } | null>(null)
  // Consumed once by its explicit start; every later command clears it.
  const withinChunkOffsetRef = useRef<{ index: number;
    fraction: number } | null>(null)

  const beginCommand = useCallback(() => {
    withinChunkOffsetRef.current = null
    commandRef.current.abort()
    commandRef.current = new AbortController()
  }, [])
  const commandSignal = useCallback(() => commandRef.current.signal, [])
  /** Settle the pending start only if it belongs to the epoch that produced this outcome. */
  const settleStart = useCallback((start: PlaybackStart, epoch = commandRef.current.signal) => {
    if (startRef.current?.signal === epoch) {
      startRef.current.settle(start)
    }
  }, [])

  // Increment generation whenever polling stops. Late async responses then fail
  // their generation fence and cannot overwrite newer playback/navigation state.
  const stopMobilePolling = useCallback(() => {
    if (mobilePollTimerRef.current !== null) {
      window.clearTimeout(mobilePollTimerRef.current)
      mobilePollTimerRef.current = null
    }
    mobilePollGenerationRef.current += 1
  }, [])

  const resetMobileForegroundSync = useCallback(() => {
    stopMobilePolling()
    mobileForegroundReadyRef.current = false
    mobileForegroundSyncRef.current = null
  }, [stopMobilePolling])

  const clearBrowserAudioCache = useCallback(() => {
    browserAudioCacheRef.current.clear()
  }, [])

  const cancelNavigation = useCallback(() => {
    navigationIntentRef.current += 1
    mobileSkipDeltaRef.current = 0
    queuedTargetIndexRef.current = null
    pendingTargetIndexRef.current = null
    preloadTargetRef.current = null
    mobileQueuedIndexRef.current = null
    mobilePendingIndexRef.current = null
    if (navigationFrameRef.current !== null) {
      window.cancelAnimationFrame(navigationFrameRef.current)
    }
    if (mobileNavigationFrameRef.current !== null) {
      window.cancelAnimationFrame(mobileNavigationFrameRef.current)
    }
    navigationFrameRef.current = null
    mobileNavigationFrameRef.current = null
  }, [])

  const finishPlayback = useCallback(() => {
    resetMobileForegroundSync()
    startingRef.current = false
    mobileModeRef.current = false
    mobilePlaybackRef.current = null
    playingRef.current = false
    currentPlayingIndexRef.current = null
    navigationInFlightRef.current = false
    queuedTargetIndexRef.current = null
    pendingTargetIndexRef.current = null
    preloadTargetRef.current = null
    mobileQueuedIndexRef.current = null
    mobilePendingIndexRef.current = null
    setState((prev) => ({
      ...prev,
      status: 'idle',
      message: '',
      ...EMPTY_PLAYBACK_STATE,
    }))
  }, [resetMobileForegroundSync])

  const isCurrentJob = useCallback((jobId: number) => jobIdRef.current === jobId, [])

  // Native global timeline is source of truth on mobile. Convert it back into
  // existing chunk-local UI/highlight fields through binary-searched boundaries.
  const updateNativePlaybackState = useCallback((nativeState: NativeAudioState) => {
    if (!mobileModeRef.current) {
      return
    }
    if (nativeState.status === 'ended') {
      resetMobileForegroundSync()
      mobilePlaybackRef.current = null
      mobileModeRef.current = false
      void remote(castModeRef).stop().catch((err: unknown) => {
        logTtsDiagnostic('[tts-playback] native reset failed', { error: nativeTtsErrorDetail(err) }, 'warn')
      })
      finishPlayback()
      return
    }
    if (nativeState.status === 'error') {
      pausedRef.current = true
      playingRef.current = false
      setState((prev) => ({
        ...prev,
        status: 'error',
        message: nativeState.error || i18n.t('tts.status.nativePlaybackFailed'),
      }))
      return
    }

    const playback = mobilePlaybackRef.current
    if (!playback) {
      return
    }
    const timing = findPlaybackChunk(playback, nativeState.currentTime)
    if (!timing) {
      return
    }
    const chunk = chunksRef.current[timing.index]
    if (!chunk) {
      return
    }

    const localTime = Math.min(
      Math.max(nativeState.currentTime - timing.startSec, 0),
      timing.durationSec,
    )
    currentPlayingIndexRef.current = timing.index
    nextPlayIndexRef.current = Math.min(timing.index + 1, totalChunksRef.current)
    playingRef.current = nativeState.isPlaying
    if (nativeState.status === 'idle' && !mobileNavigationInFlightRef.current) {
      pausedRef.current = true
    }
    if (nativeState.isPlaying) {
      pausedRef.current = false
    }
    setState((prev) => ({
      ...prev,
      status: nativeState.isPlaying
        ? 'playing'
        : (nativeState.status === 'idle' ? 'paused' : 'loading'),
      message: nativeState.buffering ? i18n.t('tts.status.buffering') : '',
      chunksGenerated: totalChunksRef.current,
      chunksPlayed: timing.index,
      currentText: chunk.text,
      currentChunkIndex: timing.index,
      pendingChunkIndex: null,
      currentChunkId: chunk.id,
      currentChunkProgress: timing.durationSec > 0 ? Math.min(localTime / timing.durationSec, 1) : 0,
      currentChunkTime: localTime,
      currentChunkDuration: timing.durationSec,
    }))
  }, [finishPlayback, resetMobileForegroundSync])

  // One non-overlapping foreground poll replaces plugin high-frequency events.
  // Polling pauses while hidden and while seek worker owns player state.
  const startMobilePolling = useCallback(() => {
    stopMobilePolling()
    const generation = mobilePollGenerationRef.current
    const schedule = () => {
      if (
        generation !== mobilePollGenerationRef.current ||
        !mobileModeRef.current ||
        backgrounded(castModeRef)
      ) {
        return
      }
      mobilePollTimerRef.current = window.setTimeout(() => {
        mobilePollTimerRef.current = null
        void poll()
      }, MOBILE_PROGRESS_UPDATE_MS)
    }
    async function poll() {
      try {
        if (!mobileNavigationInFlightRef.current) {
          const nativeState = await remote(castModeRef).getState()
          if (
            generation !== mobilePollGenerationRef.current ||
            !mobileModeRef.current ||
            backgrounded(castModeRef) ||
            mobileNavigationInFlightRef.current
          ) {
            return
          }
          updateNativePlaybackState(nativeState)
        }
      } catch (err) {
        if (generation === mobilePollGenerationRef.current) {
          logTtsDiagnostic(
            '[tts-playback] native state poll failed',
            { error: nativeTtsErrorDetail(err) },
            'warn',
          )
        }
      } finally {
        schedule()
      }
    }
    schedule()
  }, [stopMobilePolling, updateNativePlaybackState])

  // After lock/background, read native state once before any UI command. Concurrent
  // callers share one promise so several taps cannot launch duplicate bridge calls.
  const syncMobileForegroundState = useCallback((): Promise<void> => {
    if (startingRef.current || !mobileModeRef.current || backgrounded(castModeRef)) {
      return Promise.resolve()
    }
    if (mobileForegroundReadyRef.current) {
      startMobilePolling()
      return Promise.resolve()
    }
    const existing = mobileForegroundSyncRef.current
    if (existing) {
      return existing
    }

    stopMobilePolling()
    const generation = mobilePollGenerationRef.current
    const task: Promise<void> = (async () => {
      const nativeState = await remote(castModeRef).getState()
      if (
        generation !== mobilePollGenerationRef.current ||
        backgrounded(castModeRef) ||
        !mobileModeRef.current
      ) {
        return
      }

      if (!mobileNavigationInFlightRef.current) {
        mobilePendingIndexRef.current = null
      }
      updateNativePlaybackState(nativeState)
      mobileForegroundReadyRef.current = true
      startMobilePolling()
    })()
    mobileForegroundSyncRef.current = task
    const clearTask = () => {
      if (mobileForegroundSyncRef.current === task) {
        mobileForegroundSyncRef.current = null
      }
    }
    task.then(clearTask, clearTask)
    return task
  }, [startMobilePolling, stopMobilePolling, updateNativePlaybackState])

  /** Commit playing only after the browser acknowledges it.
   * Resume reuses the source/currentTime and the same attempt fences as a new target. */
  const playIndex = useCallback((index: number, resumeCurrent = false) => {
    const audio = audioRef.current
    if (!audio || pausedRef.current) {
      return false
    }
    if (index >= totalChunksRef.current) {
      nextPlayIndexRef.current = totalChunksRef.current
      finishPlayback()
      return true
    }
    const item = browserAudioCacheRef.current.get(index)
    if (!item) {
      return false
    }
    let withinChunkFraction: number | null = null
    if (withinChunkOffsetRef.current?.index === index) {
      withinChunkFraction = withinChunkOffsetRef.current.fraction
      withinChunkOffsetRef.current = null
    }

    const playJobId = jobIdRef.current
    const playNavigationIntent = navigationIntentRef.current
    const playAttemptId = ++playbackAttemptRef.current
    const currentAttempt = () => jobIdRef.current === playJobId &&
      navigationIntentRef.current === playNavigationIntent && playbackAttemptRef.current === playAttemptId &&
      currentPlayingIndexRef.current === index && !pausedRef.current
    const fail = (err: unknown) => {
      if (!currentAttempt()) {
        return
      }
      playingRef.current = false
      if (isTransientPlaybackInterruption(err)) {
        setState(prev => ({
          ...prev,
          status: 'loading',
          message: i18n.t('tts.status.switchingChunk'),
        }))
        return
      }
      pausedRef.current = true
      pendingTargetIndexRef.current = null
      setState(prev => ({
        ...prev,
        status: 'error',
        pendingChunkIndex: null,
        message: nativeTtsErrorMessage(err),
      }))
    }

    nextPlayIndexRef.current = index + 1
    currentPlayingIndexRef.current = index
    pendingTargetIndexRef.current = index
    playingRef.current = false
    try {
      if (!resumeCurrent) {
        audio.src = item.url
        audio.currentTime = 0
      }
      audio.playbackRate = playbackRateRef.current
      setState(prev => ({
        ...prev,
        status: 'loading',
        message: i18n.t('tts.status.preparingPlayback'),
        pendingChunkIndex: index,
      }))
      const begin = () => {
        audio.play().then(() => {
          if (!currentAttempt()) {
            return
          }
          playingRef.current = true
          pendingTargetIndexRef.current = null
          const duration = Number.isFinite(audio.duration) ? audio.duration : 0
          const time = Number.isFinite(audio.currentTime) ? audio.currentTime : 0
          setState(prev => ({
            ...prev,
            status: 'playing',
            message: '',
            chunksPlayed: index,
            currentText: item.text,
            currentChunkIndex: index,
            pendingChunkIndex: null,
            currentChunkId: item.chunkId,
            currentChunkTime: time,
            currentChunkDuration: duration,
            currentChunkProgress: duration > 0 ? Math.min(time / duration, 1) : 0,
          }))
          settleStart('started')
        }).catch(fail)
      }
      if (withinChunkFraction !== null && !resumeCurrent) {
        // The duration is only known once metadata is in; start from the
        // proportional position instead of the chunk boundary. Superseded
        // attempts drop out through the same currentAttempt fence.
        const seekAndBegin = () => {
          if (!currentAttempt()) {
            return
          }
          const duration = Number.isFinite(audio.duration) ? audio.duration : 0
          if (duration > 0) {
            audio.currentTime = Math.min(withinChunkFraction * duration, Math.max(duration - 0.05, 0))
            logTtsDiagnostic('[tts-playback] proportional start', {
              chunkId: item.chunkId,
              fraction: Math.round(withinChunkFraction * 100) / 100,
              seconds: Math.round(audio.currentTime * 100) / 100,
              duration: Math.round(duration * 100) / 100,
            })
          }
          begin()
        }
        if (audio.readyState >= HTMLMediaElement.HAVE_METADATA) {
          seekAndBegin()
        } else {
          audio.addEventListener('loadedmetadata', seekAndBegin, { once: true })
        }
      } else {
        begin()
      }
      return true
    } catch (err) {
      fail(err)
      return false
    }
  }, [finishPlayback, settleStart])

  const loadChunk = useCallback(async (
    index: number,
    jobId: number,
    shouldAccept: () => boolean,
  ): Promise<boolean> => {
    const chunks = chunksRef.current
    const options = optionsRef.current
    if (browserAudioCacheRef.current.has(index)) {
      return true
    }
    if (!options || index < 0 || index >= chunks.length) {
      return false
    }

    let promise = browserAudioCacheRef.current.getLoading(index)
    if (!promise) {
      const chunk = chunks[index]
      if (!options.documentUrl) {
        throw new Error(i18n.t('tts.status.playbackNeedsDocument'))
      }

      promise = getNativeSavedAudiobookChunk(options.documentUrl, chunk, index, options).then((nativeSaved) => {
        if (!nativeSaved) {
          return null
        }
        return {
          index,
          chunkId: chunk.id,
          text: chunk.text,
          wav: nativeSaved.wav,
        }
      })
      browserAudioCacheRef.current.trackLoading(index, promise)
    }

    let loaded
    try {
      loaded = await promise
    } catch (error) {
      if (jobIdRef.current !== jobId || !shouldAccept()) {
        return false
      }
      throw error
    }
    if (jobIdRef.current !== jobId || !shouldAccept()) {
      return false
    }
    if (!loaded) {
      throw new Error(i18n.t('tts.status.missingSavedChunk'))
    }
    if (browserAudioCacheRef.current.has(index)) {
      return true
    }

    browserAudioCacheRef.current.enqueue(loaded)
    setState((prev) => ({
      ...prev,
      chunksGenerated: browserAudioCacheRef.current.generatedCount,
    }))
    return true
  }, [])

  // Single speculative desktop worker. New anchor replaces queued target; stale work
  // is rejected by job/navigation ids and never commits obsolete audio.
  const runPreloadWorker = useCallback(async () => {
    if (preloadInFlightRef.current) {
      return
    }
    preloadInFlightRef.current = true

    try {
      while (preloadTargetRef.current) {
        const target = preloadTargetRef.current
        preloadTargetRef.current = null

        for (let offset = 1; offset <= 2; offset++) {
          const index = target.anchorIndex + offset
          const isCurrentTarget = () => (
            jobIdRef.current === target.jobId &&
            navigationIntentRef.current === target.navigationIntent
          )
          if (index >= totalChunksRef.current || !isCurrentTarget()) {
            break
          }
          try {
            await loadChunk(index, target.jobId, isCurrentTarget)
          } catch {
            break
          }
        }
      }
    } finally {
      preloadInFlightRef.current = false
    }
  }, [loadChunk])

  const preloadAround = useCallback((
    anchorIndex: number,
    jobId: number,
    navigationIntent: number,
  ) => {
    preloadTargetRef.current = {
      anchorIndex,
      jobId,
      navigationIntent,
    }
    void runPreloadWorker()
  }, [runPreloadWorker])

  const clampChunkIndex = useCallback((index: number) => Math.min(
    Math.max(index, 0),
    Math.max(totalChunksRef.current - 1, 0),
  ), [])

  // Serialize mobile seeks and apply latest-target-wins. Intermediate queued targets
  // are replaced before commit, keeping rapid skips bounded to one bridge command.
  const runMobileNavigationWorker = useCallback(async () => {
    if (mobileNavigationInFlightRef.current) {
      return
    }
    const jobId = jobIdRef.current
    mobileNavigationInFlightRef.current = true
    try {
      while (mobileQueuedIndexRef.current !== null && mobileModeRef.current && jobIdRef.current === jobId) {
        const targetIndex = mobileQueuedIndexRef.current
        const playAfterSeek = mobileQueuedPlayRef.current
        const intent = navigationIntentRef.current
        const epoch = commandRef.current.signal
        mobileQueuedIndexRef.current = null
        const timing = mobilePlaybackRef.current?.chunks[targetIndex]
        if (!timing) {
          continue
        }
        const current = () => isCurrentJob(jobId) && mobileModeRef.current && navigationIntentRef.current === intent
        if (!current()) {
          continue
        }
        mobilePendingIndexRef.current = targetIndex
        setState(prev => ({
          ...prev,
          status: 'loading',
          message: i18n.t('tts.status.seekingChunk', {
            current: targetIndex + 1,
            total: totalChunksRef.current,
          }),
          pendingChunkIndex: targetIndex,
        }))
        try {
          let seekSeconds = timing.startSec
          if (withinChunkOffsetRef.current?.index === targetIndex) {
            seekSeconds = chunkSeekSeconds(timing, withinChunkOffsetRef.current.fraction)
            withinChunkOffsetRef.current = null
          }
          const nativeState = await remote(castModeRef).seek(seekSeconds, current)
          if (!current()) {
            continue
          }
          updateNativePlaybackState(nativeState)
          if (playAfterSeek) {
            pausedRef.current = false
            const played = await remote(castModeRef).play(() => current() && !pausedRef.current)
            if (!current() || pausedRef.current) {
              continue
            }
            updateNativePlaybackState(played)
            settleStart('started', epoch)
          }
        } catch (error) {
          if (!current()) {
            continue
          }
          pausedRef.current = true
          playingRef.current = false
          setState(prev => ({
            ...prev,
            status: 'error',
            message: nativeTtsErrorMessage(error),
            pendingChunkIndex: null,
          }))
        }
      }
    } finally {
      if (jobIdRef.current === jobId) {
        mobilePendingIndexRef.current = null
        mobileNavigationInFlightRef.current = false
        if (mobileModeRef.current) {
          setState(prev => ({
            ...prev,
            pendingChunkIndex: null,
          }))
        }
      }
    }
  }, [isCurrentJob, settleStart, updateNativePlaybackState])

  // Coalesce taps within one animation frame before starting serialized seek worker.
  const seekMobileToChunk = useCallback((index: number, playAfterSeek = false) => {
    if (!mobileModeRef.current || totalChunksRef.current === 0) {
      return
    }
    if (withinChunkOffsetRef.current && withinChunkOffsetRef.current.index !== index) {
      withinChunkOffsetRef.current = null
    }
    mobileQueuedIndexRef.current = clampChunkIndex(index)
    mobileQueuedPlayRef.current = playAfterSeek
    if (mobileNavigationInFlightRef.current || mobileNavigationFrameRef.current !== null) {
      return
    }
    mobileNavigationFrameRef.current = window.requestAnimationFrame(() => {
      mobileNavigationFrameRef.current = null
      const jobId = jobIdRef.current
      void runMobileNavigationWorker().catch((err: unknown) => {
        if (jobIdRef.current !== jobId || !mobileModeRef.current) {
          return
        }
        pausedRef.current = true
        playingRef.current = false
        mobileQueuedIndexRef.current = null
        mobilePendingIndexRef.current = null
        setState((prev) => ({
          ...prev,
          status: 'error',
          message: nativeTtsErrorMessage(err),
          pendingChunkIndex: null,
        }))
      })
    })
  }, [clampChunkIndex, runMobileNavigationWorker])

  // Android WebView can deliver touch skips faster than audio.pause(), src
  // changes, and audio.play() promises settle. Keep one foreground loader and
  // commit a target only if it is still the newest navigation intent.
  const runNavigationWorker = useCallback(async () => {
    if (navigationInFlightRef.current || totalChunksRef.current === 0) {
      return
    }
    navigationInFlightRef.current = true

    try {
      while (queuedTargetIndexRef.current !== null && totalChunksRef.current > 0) {
        const targetIndex = queuedTargetIndexRef.current
        queuedTargetIndexRef.current = null

        const audio = audioRef.current
        if (!audio) {
          return
        }

        const jobId = jobIdRef.current
        const navigationIntent = navigationIntentRef.current
        pendingTargetIndexRef.current = targetIndex

        pausedRef.current = false
        playingRef.current = false
        playbackAttemptRef.current += 1
        audio.pause()
        nextPlayIndexRef.current = targetIndex

        setState((prev) => ({
          ...prev,
          status: 'loading',
          message: i18n.t('tts.status.loadingChunk', {
            current: targetIndex + 1,
            total: totalChunksRef.current,
          }),
          pendingChunkIndex: targetIndex,
          currentChunkProgress: 0,
          currentChunkTime: 0,
          currentChunkDuration: 0,
        }))

        const isCurrentTarget = () => (
          isCurrentJob(jobId) &&
          navigationIntentRef.current === navigationIntent && !pausedRef.current
        )
        let loaded = false
        try {
          loaded = await loadChunk(targetIndex, jobId, isCurrentTarget)
        } catch (error) {
          if (isCurrentTarget()) {
            pausedRef.current = true
            pendingTargetIndexRef.current = null
            setState(prev => ({
              ...prev,
              status: 'error',
              message: nativeTtsErrorMessage(error),
              pendingChunkIndex: null,
            }))
          }
        }
        if (!loaded || !isCurrentTarget()) {
          continue
        }

        browserAudioCacheRef.current.prune(
          targetIndex,
          currentPlayingIndexRef.current,
          totalChunksRef.current,
        )
        if (playIndex(targetIndex) && navigationIntentRef.current === navigationIntent) {
          preloadAround(targetIndex, jobId, navigationIntent)
        }
      }
    } finally {
      navigationInFlightRef.current = false
    }
  }, [isCurrentJob, loadChunk, playIndex, preloadAround])

  const startPlaybackAt = useCallback((index: number) => {
    if (totalChunksRef.current === 0) {
      return
    }
    if (withinChunkOffsetRef.current && withinChunkOffsetRef.current.index !== index) {
      withinChunkOffsetRef.current = null
    }
    queuedTargetIndexRef.current = clampChunkIndex(index)
    navigationIntentRef.current += 1
    preloadTargetRef.current = null

    if (navigationInFlightRef.current || navigationFrameRef.current !== null) {
      return
    }
    navigationFrameRef.current = window.requestAnimationFrame(() => {
      navigationFrameRef.current = null
      const jobId = jobIdRef.current
      void runNavigationWorker().catch((err: unknown) => {
        if (jobIdRef.current !== jobId) {
          return
        }
        pausedRef.current = false
        playingRef.current = false
        setState((prev) => ({
          ...prev,
          status: 'error',
          message: nativeTtsErrorMessage(err),
        }))
      })
    })
  }, [clampChunkIndex, runNavigationWorker])

  useEffect(() => {
    playbackRateRef.current = normalizePlaybackRate(playbackRate)
    if (audioRef.current) {
      audioRef.current.playbackRate = playbackRateRef.current
    }
    if (mobileModeRef.current && nativeAudioInitializedRef.current) {
      void remote(castModeRef).setRate(playbackRateRef.current).catch((err: unknown) => {
        logTtsDiagnostic('[tts-playback] native rate update failed', { error: nativeTtsErrorDetail(err) }, 'warn')
      })
    }
  }, [playbackRate])

  useEffect(() => {
    const audio = new Audio()
    audio.preload = 'auto'
    audio.playbackRate = playbackRateRef.current
    audioRef.current = audio

    const updateProgress = () => {
      if (pendingTargetIndexRef.current !== null) {
        return
      }
      const duration = Number.isFinite(audio.duration) ? audio.duration : 0
      const currentTime = Number.isFinite(audio.currentTime) ? audio.currentTime : 0
      setState((prev) => ({
        ...prev,
        currentChunkTime: currentTime,
        currentChunkDuration: duration,
        currentChunkProgress: duration > 0 ? Math.min(currentTime / duration, 1) : 0,
      }))
    }

    const handleEnded = () => {
      if (!playingRef.current || pausedRef.current) {
        return
      }
      const finishedIndex = currentPlayingIndexRef.current
      setState((prev) => ({
        ...prev,
        chunksPlayed: finishedIndex === null
          ? prev.chunksPlayed + 1
          : Math.max(prev.chunksPlayed, finishedIndex + 1),
        currentChunkProgress: 1,
      }))
      const nextIndex = (finishedIndex ?? nextPlayIndexRef.current - 1) + 1
      if (nextIndex >= totalChunksRef.current) {
        finishPlayback()
        return
      }
      void startPlaybackAt(nextIndex)
    }

    audio.addEventListener('timeupdate', updateProgress)
    audio.addEventListener('durationchange', updateProgress)
    audio.addEventListener('loadedmetadata', updateProgress)
    audio.addEventListener('ended', handleEnded)
    return () => {
      jobIdRef.current += 1
      navigationIntentRef.current += 1
      mobileModeRef.current = false
      audio.pause()
      audio.removeEventListener('timeupdate', updateProgress)
      audio.removeEventListener('durationchange', updateProgress)
      audio.removeEventListener('loadedmetadata', updateProgress)
      audio.removeEventListener('ended', handleEnded)
      if (navigationFrameRef.current !== null) {
        window.cancelAnimationFrame(navigationFrameRef.current)
        navigationFrameRef.current = null
      }
      audioRef.current = null
      clearBrowserAudioCache()
    }
  }, [clearBrowserAudioCache, finishPlayback, startPlaybackAt])

  useEffect(() => {
    const handleVisibilityChange = () => {
      if (backgrounded(castModeRef)) {
        resetMobileForegroundSync()
        return
      }
      void syncMobileForegroundState().catch((err: unknown) => {
        logTtsDiagnostic('[tts-playback] foreground sync failed', { error: nativeTtsErrorDetail(err) }, 'warn')
      })
    }
    document.addEventListener('visibilitychange', handleVisibilityChange)
    return () => {
      document.removeEventListener('visibilitychange', handleVisibilityChange)
      resetMobileForegroundSync()
      if (mobileNavigationFrameRef.current !== null) {
        window.cancelAnimationFrame(mobileNavigationFrameRef.current)
        mobileNavigationFrameRef.current = null
      }
      if (nativeAudioInitializedRef.current) {
        nativeAudioInitializedRef.current = false
        void remote(castModeRef).dispose().catch((err: unknown) => {
          logTtsDiagnostic('[tts-playback] native dispose failed', { error: nativeTtsErrorDetail(err) }, 'warn')
        })
      }
    }
  }, [resetMobileForegroundSync, syncMobileForegroundState])

  const preload = useCallback(() => {
    const jobId = jobIdRef.current
    setState((prev) => (prev.status === 'idle'
      ? {
        ...prev,
        status: 'loading',
        message: i18n.t('tts.status.checkingNative'),
        progress: undefined,
      }
      : prev))

    void getNativeTtsCapabilities().then((capabilities) => {
      if (jobIdRef.current !== jobId) {
        return
      }
      logTtsDiagnostic('[tts-native] capabilities', summarizeTtsCapabilities(capabilities))
      nativeMobilePlatformRef.current = isNativeMobilePlatform(capabilities.platform)
      setState((prev) => ({
        ...prev,
        status: prev.status === 'loading' ? (capabilities.available ? 'idle' : 'error') : prev.status,
        message: prev.status === 'loading' ? (capabilities.available ? '' : capabilities.reason) : prev.message,
      }))
    })
  }, [])

  // Prepare/reuse native single track, load it once, then let platform session own
  // playback while React polls and maps global time back to chunks.
  const startNativePlayback = useCallback(async (
    chunks: TtsChunk[], options: TtsOptions, jobId: number, startIndex: number, epoch: AbortSignal,
  ) => {
    if (!options.documentUrl) {
      throw new Error(i18n.t('tts.status.playbackNeedsDocument'))
    }
    const current = () => isCurrentJob(jobId) && mobileModeRef.current
    mobileModeRef.current = true
    setState(prev => ({
      ...prev,
      status: 'loading',
      message: i18n.t('tts.status.preparingPlayback'),
    }))
    const preparedAt = performance.now()
    const playback = await prepareNativeAudiobookPlayback(options.documentUrl, chunks, options)
    logTtsDiagnostic('[tts-playback] native preparation completed', {
      chunks: playback.chunks.length,
      elapsedMs: Math.round(performance.now() - preparedAt),
    })
    if (!current()) {
      return
    }
    if (!playbackMatchesChunks(playback, chunks)) {
      throw new Error(i18n.t('tts.status.nativePlaybackFailed'))
    }
    mobilePlaybackRef.current = playback
    if (castModeRef.current) {
      castAudio.setReader(playback, chunks)
    }
    nativeAudioInitializedRef.current = true
    await remote(castModeRef).initialize()
    if (!current()) {
      return
    }
    const sourceAt = performance.now()
    await remote(castModeRef).setSource({
      src: playback.audioUrl,
      title: playback.title || options.title || 'Papercut Audiobook',
      artist: 'Papercut',
    }, current)
    logTtsDiagnostic('[tts-playback] native source loaded', { elapsedMs: Math.round(performance.now() - sourceAt) })
    if (!current()) {
      return
    }
    await remote(castModeRef).setRate(playbackRateRef.current, current)
    if (!current()) {
      return
    }
    let seekSeconds = playback.chunks[startIndex].startSec
    if (withinChunkOffsetRef.current?.index === startIndex) {
      seekSeconds = chunkSeekSeconds(playback.chunks[startIndex], withinChunkOffsetRef.current.fraction)
      withinChunkOffsetRef.current = null
    }
    logTtsDiagnostic('[tts-playback] native start seek', {
      chunkIndex: startIndex,
      seekSeconds: Math.round(seekSeconds * 100) / 100,
    })
    const target = await remote(castModeRef).seek(seekSeconds, current)
    if (!current()) {
      return
    }
    const wasPaused = pausedRef.current
    startingRef.current = false
    // A seek reply is not a playing acknowledgement; keep startup loading until Play completes.
    if (wasPaused) {
      updateNativePlaybackState(target)
      await syncMobileForegroundState()
      return
    }
    pausedRef.current = false
    const played = await remote(castModeRef).play(() => current() && !pausedRef.current)
    if (!current() || pausedRef.current) {
      return
    }
    updateNativePlaybackState(played)
    settleStart('started', epoch)
    await syncMobileForegroundState()
  }, [isCurrentJob, settleStart, syncMobileForegroundState, updateNativePlaybackState])

  const speak = useCallback((chunks: readonly TtsChunk[], options: TtsOptions, startIndex = 0) => {
    const speakableChunks = chunks.filter((chunk) => chunk.text.trim())
    if (!Number.isSafeInteger(startIndex) || startIndex < 0 || startIndex >= speakableChunks.length) {
      return false
    }

    beginCommand()
    const epoch = commandRef.current.signal
    const nextJobId = jobIdRef.current + 1
    jobIdRef.current = nextJobId
    sourceChunksRef.current = chunks
    startingRef.current = true
    nextPlayIndexRef.current = startIndex
    currentPlayingIndexRef.current = null
    totalChunksRef.current = speakableChunks.length
    pausedRef.current = false
    playingRef.current = false
    playbackAttemptRef.current += 1
    cancelNavigation()
    chunksRef.current = speakableChunks
    optionsRef.current = options
    audioRef.current?.pause()
    resetMobileForegroundSync()
    mobilePlaybackRef.current = null
    mobileQueuedIndexRef.current = null
    mobilePendingIndexRef.current = null
    mobileNavigationInFlightRef.current = false
    const nativeCleanup = mobileModeRef.current && nativeAudioInitializedRef.current
      ? remote(castModeRef).stop()
      : Promise.resolve()
    mobileModeRef.current = false
    clearBrowserAudioCache()

    setState((prev) => ({
      ...prev,
      status: 'loading',
      message: i18n.t('tts.status.checkingSaved'),
      progress: undefined,
      chunksGenerated: 0,
      chunksPlayed: startIndex,
      chunksTotal: speakableChunks.length,
      chunkSummaries: speakableChunks.map((chunk, index) => ({
        index,
        chunkId: chunk.id,
        textPreview: textPreview(chunk.text),
      })),
      chunks: speakableChunks,
      ...EMPTY_PLAYBACK_STATE,
    }))

    void nativeCleanup
      .then(() => getNativeTtsCapabilities())
      .then((capabilities) => {
        if (!isCurrentJob(nextJobId)) {
          return
        }
        nativeMobilePlatformRef.current = isNativeMobilePlatform(capabilities.platform)
        // cast: a saved audiobook goes to the TV while casting, through the same branch
        // on every platform.
        castModeRef.current = isCasting()
        if (nativeMobilePlatformRef.current || castModeRef.current) {
          return startNativePlayback(speakableChunks, options, nextJobId, startIndex, epoch)
        }
        startingRef.current = false
        if (!pausedRef.current) {
          startPlaybackAt(startIndex)
        }
      })
      .catch((err: unknown) => {
        if (!isCurrentJob(nextJobId)) {
          return
        }
        setState((prev) => ({
          ...prev,
          status: 'error',
          message: nativeTtsErrorMessage(err),
        }))
      })
      .finally(() => {
        if (jobIdRef.current === nextJobId) {
          startingRef.current = false
        }
      })
    return true
  }, [beginCommand, cancelNavigation, clearBrowserAudioCache, isCurrentJob, resetMobileForegroundSync, startNativePlayback, startPlaybackAt])

  const pause = useCallback(() => {
    beginCommand()
    pausedRef.current = true
    playingRef.current = false
    playbackAttemptRef.current += 1
    cancelNavigation()
    const jobId = jobIdRef.current
    const intent = navigationIntentRef.current
    const current = () => jobIdRef.current === jobId && navigationIntentRef.current === intent
    if (mobileModeRef.current) {
      void syncMobileForegroundState()
        .then(() => {
          if (current()) {
            pausedRef.current = true
          }
          return remote(castModeRef).pause(current)
        })
        .then(nativeState => {
          if (current()) {
            updateNativePlaybackState(nativeState)
          }
        })
        .catch((err: unknown) => {
          if (current()) {
            setState(prev => ({
              ...prev,
              status: 'error',
              message: nativeTtsErrorMessage(err),
            }))
          }
        })
    } else {
      audioRef.current?.pause()
    }
    setState(prev => ({
      ...prev,
      status: 'paused',
      pendingChunkIndex: null,
    }))
  }, [beginCommand, cancelNavigation, syncMobileForegroundState, updateNativePlaybackState])

  const resume = useCallback(() => {
    beginCommand()
    pausedRef.current = false
    cancelNavigation()
    if (startingRef.current) {
      return
    }
    const jobId = jobIdRef.current
    const intent = navigationIntentRef.current
    const current = () => jobIdRef.current === jobId && navigationIntentRef.current === intent
    if (mobileModeRef.current) {
      void syncMobileForegroundState()
        .then(() => {
          if (current()) {
            pausedRef.current = false
          }
          return remote(castModeRef).play(current)
        })
        .then(nativeState => {
          if (current()) {
            updateNativePlaybackState(nativeState)
          }
        })
        .catch((err: unknown) => {
          if (current()) {
            setState(prev => ({
              ...prev,
              status: 'error',
              message: nativeTtsErrorMessage(err),
            }))
          }
        })
      return
    }
    const audio = audioRef.current
    if (audio?.src && !audio.ended && currentPlayingIndexRef.current !== null) {
      const index = currentPlayingIndexRef.current
      if (playIndex(index, true) && current()) {
        preloadAround(index, jobId, intent)
      }
    } else {
      startPlaybackAt(nextPlayIndexRef.current)
    }
  }, [beginCommand, cancelNavigation, playIndex, preloadAround, startPlaybackAt, syncMobileForegroundState, updateNativePlaybackState])

  // Mobile first synchronizes after backgrounding, then bases relative skip on
  // newest queued/pending/native index. Desktop uses its separate loader state.
  const skipByChunks = useCallback((delta: number) => {
    if (totalChunksRef.current === 0) {
      return
    }
    beginCommand()

    if (mobileModeRef.current) {
      mobileSkipDeltaRef.current += delta
      const jobId = jobIdRef.current
      const intent = ++navigationIntentRef.current
      void syncMobileForegroundState()
        .then(() => {
          if (jobIdRef.current !== jobId || navigationIntentRef.current !== intent || !mobileModeRef.current || totalChunksRef.current === 0) {
            return
          }
          const activePendingIndex = mobileNavigationInFlightRef.current
            ? mobilePendingIndexRef.current
            : null
          const currentIndex = mobileQueuedIndexRef.current ??
            activePendingIndex ??
            currentPlayingIndexRef.current ??
            Math.max(nextPlayIndexRef.current - 1, 0)
          const relative = mobileSkipDeltaRef.current
          mobileSkipDeltaRef.current = 0
          seekMobileToChunk(currentIndex + relative)
        })
        .catch((err: unknown) => {
          if (jobIdRef.current !== jobId || navigationIntentRef.current !== intent) {
            return
          }
          mobileSkipDeltaRef.current = 0
          setState((prev) => ({
            ...prev,
            status: 'error',
            message: nativeTtsErrorMessage(err),
          }))
        })
      return
    }

    const currentIndex = queuedTargetIndexRef.current ??
      pendingTargetIndexRef.current ??
      currentPlayingIndexRef.current ??
      Math.max(nextPlayIndexRef.current - 1, 0)
    pausedRef.current = false
    startPlaybackAt(currentIndex + delta)
  }, [beginCommand, seekMobileToChunk, startPlaybackAt, syncMobileForegroundState])

  const jumpToChunk = useCallback((index: number, playAfterSeek = false) => {
    if (totalChunksRef.current === 0) {
      return
    }
    beginCommand()
    mobileSkipDeltaRef.current = 0
    if (mobileModeRef.current) {
      const jobId = jobIdRef.current
      const intent = ++navigationIntentRef.current
      void syncMobileForegroundState().then(() => {
        if (!isCurrentJob(jobId) || navigationIntentRef.current !== intent || !mobileModeRef.current) {
          return
        }
        seekMobileToChunk(index, playAfterSeek)
      }).catch((err: unknown) => {
        if (jobIdRef.current === jobId && navigationIntentRef.current === intent) {
          setState(prev => ({
            ...prev,
            status: 'error',
            message: nativeTtsErrorMessage(err),
          }))
        }
      })
    } else {
      startPlaybackAt(index)
    }
  }, [beginCommand, isCurrentJob, seekMobileToChunk, startPlaybackAt, syncMobileForegroundState])

  /** Start at a canonical index; the returned promise reports that start once, or null if rejected before any change.
   * An optional within-chunk fraction seeks proportionally into the chunk's narration (play-anywhere). */
  const playFromChunk = useCallback((chunks: readonly TtsChunk[], options: TtsOptions, index: number, withinChunkFraction?: number): Promise<PlaybackStart> | null => {
    if (!Number.isSafeInteger(index) || index < 0) {
      return null
    }
    const offset = typeof withinChunkFraction === 'number' &&
      Number.isFinite(withinChunkFraction) && withinChunkFraction > 0 && withinChunkFraction < 1
      ? {
        index,
        fraction: withinChunkFraction,
      }
      : null
    const canonical = sourceChunksRef.current === chunks ? chunksRef.current : chunks.filter(chunk => chunk.text.trim())
    if (index >= canonical.length) {
      return null
    }
    if (currentPlayingIndexRef.current !== null && optionsRef.current && samePlaybackOptions(optionsRef.current, options) &&
      (sourceChunksRef.current === chunks || canonical.length === chunksRef.current.length &&
        canonical.every((chunk, position) => chunk.id === chunksRef.current[position].id && chunk.text === chunksRef.current[position].text && chunk.textHash === chunksRef.current[position].textHash))) {
      jumpToChunk(index, true)
    } else if (!speak(chunks, options, index)) {
      return null
    }
    // Install after dispatch creates its epoch; navigation consumes it asynchronously.
    withinChunkOffsetRef.current = offset
    // The dispatch began this epoch; any later command aborts it and supersedes the start.
    const signal = commandRef.current.signal
    return new Promise(resolve => {
      const settle = (start: PlaybackStart) => {
        if (startRef.current?.settle !== settle) {
          return
        }
        startRef.current = null
        signal.removeEventListener('abort', supersede)
        resolve(start)
      }
      const supersede = () => settle('superseded')
      startRef.current = {
        signal,
        settle,
      }
      signal.addEventListener('abort', supersede, { once: true })
    })
  }, [jumpToChunk, speak])

  // Failures surface through player state on every path; settle the current start from that one place.
  useEffect(() => {
    if (state.status === 'error') {
      settleStart('failed')
    }
  }, [settleStart, state.status])

  // Invalidate every async generation/queue before resetting UI. Native Stop is
  // non-destructive pause+seek(0); desktop also revokes bounded Blob URLs.
  const stop = useCallback(() => {
    beginCommand()
    jobIdRef.current += 1
    startingRef.current = false
    sourceChunksRef.current = []
    nextPlayIndexRef.current = 0
    currentPlayingIndexRef.current = null
    totalChunksRef.current = 0
    pausedRef.current = false
    playingRef.current = false
    playbackAttemptRef.current += 1
    cancelNavigation()
    mobileQueuedIndexRef.current = null
    mobilePendingIndexRef.current = null
    mobileNavigationInFlightRef.current = false
    resetMobileForegroundSync()
    const shouldStopNativeAudio = mobileModeRef.current && nativeAudioInitializedRef.current
    mobileModeRef.current = false
    mobilePlaybackRef.current = null
    chunksRef.current = []
    optionsRef.current = null
    audioRef.current?.pause()
    if (shouldStopNativeAudio) {
      void remote(castModeRef).stop().catch((err: unknown) => {
        logTtsDiagnostic('[tts-playback] native reset failed', { error: nativeTtsErrorDetail(err) }, 'warn')
      })
    }
    clearBrowserAudioCache()
    setState((prev) => ({
      ...prev,
      status: 'idle',
      message: '',
      progress: undefined,
      chunksGenerated: 0,
      chunksPlayed: 0,
      chunksTotal: 0,
      chunkSummaries: [],
      chunks: [],
      ...EMPTY_PLAYBACK_STATE,
    }))
  }, [beginCommand, cancelNavigation, clearBrowserAudioCache, resetMobileForegroundSync])

  // Unmount supersedes any pending start; replacing (not just aborting) keeps StrictMode's remount usable.
  useEffect(() => beginCommand, [beginCommand])

  // cast: starting or ending casting moves the current playback to the other output
  // at the same chunk: to the TV when casting starts, back here when it stops. Paused
  // stays paused, and a lost connection lands paused so audio never bursts out here.
  useEffect(() => onCastChange((change) => {
    // A start still preparing has no playing chunk yet: hand over the chunk it asked for.
    // speak() starts a new job, so the old start's remaining steps stop.
    const index = currentPlayingIndexRef.current ?? (startingRef.current ? nextPlayIndexRef.current : null)
    const options = optionsRef.current
    if (index === null || !options || chunksRef.current.length === 0) {
      return
    }
    const wasPaused = pausedRef.current
    logTtsDiagnostic('[cast] handing playback over', {
      change,
      chunkIndex: index,
    })
    if (speak(sourceChunksRef.current, options, index) && (wasPaused || change === 'lost')) {
      pause()
    }
  }), [pause, speak])

  return {
    state,
    preload,
    speak,
    playFromChunk,
    commandSignal,
    pause,
    resume,
    jumpToChunk,
    skipBackward: () => skipByChunks(-1),
    skipForward: () => skipByChunks(1),
    stop,
    resetNativeTtsCapabilities,
  }
}
