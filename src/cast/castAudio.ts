// The cast output for the player: the same command shape as nativeMobileAudio.ts,
// backed by the `cast_*` commands, so useTtsPlayer drives a TV exactly as it
// drives the mobile platform player (prepare track → source → rate → seek → play,
// then poll state and map time to chunks).
//
// Cast differences it hides:
// - LOAD carries the start position, so setSource/seek before play only record
//   where to start, and the first play sends LOAD (no audible jump from 0).
// - The device rejects rate changes until media is loaded, so the wanted rate is
//   kept and applied from getState once the device reports a different one.
// - The TV's text: the book goes to Rust right before LOAD (`cast_set_reader`)
//   and the session worker answers the receiver's requests itself, so a paused
//   WebView (Android, screen off) cannot starve the TV. getState only passes
//   on changes of the app theme or the TV background (`cast_set_look`).
import type {
  NativeAudioSetSourcePayload,
  NativeAudioState,
} from 'tauri-plugin-native-audio-api'
import type { NativeAudiobookPlayback } from '../tts/api/nativeTts'
import { logTtsDiagnostic } from '../tts/diagnostics/TtsDiagnostics'
import type { RemoteAudio } from '../tts/playback/nativeMobileAudio'
import { createSerializedPlayer } from '../tts/playback/serializedPlayer'
import type { TtsChunk } from '../tts/types'
import {
  castApi,
  type CastLook,
  type CastReaderChunk,
  type CastState,
} from './castApi'
import { tvWave } from './tvBackground'
import {
  clearRejoined,
  isRejoined,
} from './useCastSession'

const IDLE: NativeAudioState = {
  status: 'idle',
  currentTime: 0,
  duration: 0,
  isPlaying: false,
  buffering: false,
  rate: 1,
}

let source: NativeAudioSetSourcePayload | null = null
let loaded = false
let startAt = 0
let rate = 1
let rateInFlight = false
let book: CastReaderChunk[] | null = null
let sentLook = ''

/** Strips the cast-only fields; the player only knows `NativeAudioState`. */
function toNative(state: CastState | null): NativeAudioState {
  if (!state) {
    return {
      ...IDLE,
      currentTime: startAt,
      rate,
    }
  }
  return {
    status: state.status,
    currentTime: state.currentTime,
    duration: state.duration,
    isPlaying: state.isPlaying,
    buffering: state.buffering,
    rate: state.rate,
    ...(state.error ? { error: state.error } : {}),
  }
}

/**
 * How the TV should look now: the theme the app resolved (useTheme sets it on
 * <html>; dark when unset) and the cast menu's background choice.
 */
function look(): CastLook {
  return {
    theme: document.documentElement.dataset.theme === 'light' ? 'light' : 'dark',
    wave: tvWave(),
  }
}

/** Tells the session the current look when it differs from the last one sent. */
function syncLook() {
  const now = look()
  const key = JSON.stringify(now)
  if (key === sentLook) {
    return
  }
  sentLook = key
  void castApi.setLook(now).catch((err: unknown) => {
    sentLook = ''
    logTtsDiagnostic('[cast] TV look update failed', { error: String(err) }, 'warn')
  })
}

/** Keeps the TV's look and speed in step with what the app and player want. */
function reconcile(state: CastState) {
  if (loaded) {
    syncLook()
  }
  const hasMedia = state.status === 'playing' || (state.status === 'idle' && state.duration > 0)
  if (loaded && hasMedia && Math.abs(state.rate - rate) > 0.01 && !rateInFlight) {
    rateInFlight = true
    void castApi.setRate(rate).catch(() => {}).finally(() => {
      rateInFlight = false
    })
  }
}

async function getState(): Promise<NativeAudioState> {
  const state = await castApi.getState()
  if (state) {
    reconcile(state)
  }
  return toNative(state)
}

const player = createSerializedPlayer<NativeAudioState, NativeAudioSetSourcePayload>(async () => ({
  initialize: async () => toNative(null),
  setSource: async (next) => {
    source = next
    loaded = false
    startAt = 0
    return toNative(null)
  },
  seekTo: async (position) => {
    if (!loaded) {
      startAt = position
      return toNative(null)
    }
    await castApi.seek(position)
    return getState()
  },
  play: async () => {
    if (!loaded) {
      if (!source) {
        throw new Error('No audiobook to cast')
      }
      // Text and look first: the worker sends the first window once LOAD is answered.
      if (book) {
        await castApi.setReader(book).catch((err: unknown) => {
          logTtsDiagnostic('[cast] TV text unavailable', { error: String(err) }, 'warn')
        })
      }
      sentLook = ''
      syncLook()
      await castApi.load(source.src, source.title ?? '', startAt, isRejoined())
      clearRejoined()
      loaded = true
      return {
        ...toNative(null),
        status: 'loading',
      }
    }
    await castApi.play()
    return getState()
  },
  pause: async () => {
    if (loaded) {
      await castApi.pause()
    }
    return loaded ? getState() : toNative(null)
  },
  setRate: async (next) => {
    rate = next
    if (loaded) {
      await castApi.setRate(next).catch(() => {})
    }
    return loaded ? getState() : toNative(null)
  },
  getState,
  // The session belongs to the cast button (useCastSession), not to playback.
  dispose: async () => {
    source = null
    loaded = false
    book = null
  },
}))

/**
 * Keeps the book's text for this playback (timing from the prepared track, text
 * from the chunks the player reads); the next LOAD hands it to Rust, which gives
 * it a fresh session token so the receiver drops windows from earlier playbacks.
 *
 * Example: `setReader(playback, chunks)` then `play()` → `cast_set_reader` → `cast_load`.
 */
function setReader(playback: NativeAudiobookPlayback, chunks: readonly TtsChunk[]): void {
  book = playback.chunks.map(timing => ({
    startSec: timing.startSec,
    durationSec: timing.durationSec,
    text: chunks[timing.index]?.text ?? '',
  }))
}

export const castAudio: RemoteAudio & { setReader: typeof setReader } = {
  initialize: player.initialize,
  setSource: player.setSource,
  play: player.play,
  pause: player.pause,
  seek: player.seek,
  setRate: player.setRate,
  getState: player.getState,
  // Stop on a TV means pause and rewind, like the mobile player; casting goes on.
  // Best effort: after the session ended there is nothing left to stop.
  stop: () => player.stop().catch(() => {}),
  dispose: () => player.dispose(),
  setReader,
}
