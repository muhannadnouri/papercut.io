// Typed wrappers for the `cast_*` Tauri commands (src-tauri/src/cast/commands.rs).
// The webview never talks to the Cast device or the media server itself; Rust does.
import { invoke } from '@tauri-apps/api/core'
import type { NativeAudioState } from '../tts/playback/nativeMobileAudio'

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

/** A receiver's request for text: the window from chunk `from`, or around `atSec`. */
export interface CastNeed {
  seq: number
  session: string
  from: number | null
  atSec: number | null
}

/** `NativeAudioState` plus what only a cast session has. */
export interface CastState extends NativeAudioState {
  connected: boolean
  reader: boolean
  need: CastNeed | null
}

export const castApi = {
  discoverStart: () => invoke<CastDiscovery>('cast_discover_start'),
  discoverStatus: () => invoke<CastDiscovery | null>('cast_discover_status'),
  discoverStop: () => invoke<void>('cast_discover_stop'),
  connect: (deviceId: string) => invoke<void>('cast_connect', { deviceId }),
  load: (audioUrl: string, title: string, startSec: number) =>
    invoke<void>('cast_load', {
      request: {
        audioUrl,
        title,
        startSec,
      },
    }),
  play: () => invoke<void>('cast_play'),
  pause: () => invoke<void>('cast_pause'),
  seek: (seconds: number) => invoke<void>('cast_seek', { seconds }),
  setRate: (rate: number) => invoke<void>('cast_set_rate', { rate }),
  send: (payload: string) => invoke<void>('cast_send', { payload }),
  getState: () => invoke<CastState | null>('cast_get_state'),
  disconnect: () => invoke<void>('cast_disconnect'),
}
