// Typed wrappers for the `cast_*` Tauri commands (src-tauri/src/cast/commands.rs).
// The webview never talks to the Cast device or the media server itself; Rust does.
import { invoke } from '@tauri-apps/api/core'
import type { NativeAudioState } from '../tts/playback/nativeMobileAudio'
import type { TvWave } from './tvBackground'

/** A device found by discovery. Its network address stays in Rust. */
export interface CastDevice {
  id: string
  name: string
  model: string
}

/** Shared DNS-SD status names (see `lan::dns_sd::Status`). */
export type CastDiscoveryStatus =
  | 'starting' | 'searching' | 'finished' | 'advertising' | 'idle'
  | 'unavailable' | 'denied' | 'unsupported' | 'limited'

export interface CastDiscovery {
  status: CastDiscoveryStatus
  devices: CastDevice[]
}

/** `NativeAudioState` plus what only a cast session has. */
export interface CastState extends NativeAudioState {
  connected: boolean
  /** Stopped without an error, e.g. from the Android notification's Stop. */
  ended: boolean
  /** The TV plays from its own memory, so this app may sleep or leave. */
  held: boolean
  /** The book is being sent to the TV's memory: this app must stay awake. */
  sending: boolean
}

/** The Android "Casting to <TV>" notification's text, in the app's language. */
export interface CastNotice {
  title: string
  stop: string
  channel: string
}

/** One chunk of the book text the TV shows (`reader::Chunk` in Rust). */
export interface CastReaderChunk {
  startSec: number
  durationSec: number
  text: string
}

/** How the TV looks: the app theme it mirrors and the background wave. */
export interface CastLook {
  theme: 'light' | 'dark'
  wave: TvWave
}

export const castApi = {
  discoverStart: () => invoke<CastDiscovery>('cast_discover_start'),
  discoverStatus: () => invoke<CastDiscovery | null>('cast_discover_status'),
  discoverStop: () => invoke<void>('cast_discover_stop'),
  connect: (deviceId: string, notice: CastNotice, rejoin: boolean) => invoke<void>('cast_connect', {
    deviceId,
    notice,
    rejoin,
  }),
  load: (audioUrl: string, title: string, startSec: number, resume: boolean) =>
    invoke<void>('cast_load', {
      request: {
        audioUrl,
        title,
        startSec,
        resume,
      },
    }),
  play: () => invoke<void>('cast_play'),
  pause: () => invoke<void>('cast_pause'),
  seek: (seconds: number) => invoke<void>('cast_seek', { seconds }),
  setRate: (rate: number) => invoke<void>('cast_set_rate', { rate }),
  setReader: (chunks: CastReaderChunk[]) => invoke<void>('cast_set_reader', { chunks }),
  setLook: (look: CastLook) => invoke<void>('cast_set_look', { look }),
  getState: () => invoke<CastState | null>('cast_get_state'),
  disconnect: () => invoke<void>('cast_disconnect'),
}
