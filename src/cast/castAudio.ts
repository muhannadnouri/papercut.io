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
// - getState also feeds the TV its text: the first window once the receiver is
//   ready, then one window per `need` the receiver sends, and a fresh window
//   when the app theme or the TV background choice changes, so the TV follows
//   within a poll.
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
  type CastState,
} from './castApi'
import {
  chunkIndexAt,
  readerWindow,
  type ReaderBook,
  type ReaderLook,
} from './readerWindow'
import { tvWave } from './tvBackground'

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
let book: ReaderBook | null = null
let firstWindowSent = false
let answered = 0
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
function look(): ReaderLook {
  return {
    theme: document.documentElement.dataset.theme === 'light' ? 'light' : 'dark',
    wave: tvWave(),
  }
}

/** Sends the window starting at chunk `from`, in the current look. */
function send(from: number) {
  if (!book) {
    return
  }
  const now = look()
  sentLook = JSON.stringify(now)
  void castApi.send(readerWindow(book, from, now)).catch((err: unknown) => {
    logTtsDiagnostic('[cast] text window failed', { error: String(err) }, 'warn')
  })
}

/** Keeps the TV's text and speed in step with what the player asked for. */
function reconcile(state: CastState) {
  if (book && state.reader) {
    // Only after our LOAD: LOAD wipes the receiver's text, so a window sent
    // before it (connecting while paused polls first) would be lost.
    if (loaded && !firstWindowSent && state.status !== 'loading') {
      firstWindowSent = true
      send(chunkIndexAt(book, state.currentTime))
    }
    const need = state.need
    if (need && need.seq > answered && need.session === book.session) {
      answered = need.seq
      send(need.from ?? chunkIndexAt(book, need.atSec ?? 0))
    } else if (firstWindowSent && sentLook !== JSON.stringify(look())) {
      send(chunkIndexAt(book, state.currentTime))
    }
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
    firstWindowSent = false
    answered = 0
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
      await castApi.load(source.src, source.title ?? '', startAt)
      loaded = true
      firstWindowSent = false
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
 * Gives the TV the book's text for this playback: timing from the prepared track,
 * text from the chunks the player reads. A fresh session token makes the receiver
 * drop windows from any earlier playback.
 */
function setReader(playback: NativeAudiobookPlayback, chunks: readonly TtsChunk[]): void {
  const token = new Uint8Array(16)
  crypto.getRandomValues(token)
  book = {
    session: Array.from(token, byte => byte.toString(16).padStart(2, '0')).join(''),
    audioDurationSec: playback.audioDurationSec,
    chunks: playback.chunks.map((timing, i) => ({
      i,
      startSec: timing.startSec,
      durationSec: timing.durationSec,
      text: chunks[timing.index]?.text ?? '',
    })),
  }
  firstWindowSent = false
  answered = 0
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
