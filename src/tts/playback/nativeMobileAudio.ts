import type {
  NativeAudioSetSourcePayload,
  NativeAudioState,
} from 'tauri-plugin-native-audio-api'
import {
  createSerializedPlayer,
  type IsCurrent,
} from './serializedPlayer'

// Loaded lazily: the plugin exists only on Android and iOS builds.
const player = createSerializedPlayer<NativeAudioState, NativeAudioSetSourcePayload>(
  () => import('tauri-plugin-native-audio-api'),
)

/** Share one native session setup; a failed attempt is retried by the next caller. */
export function initializeNativeAudio(): Promise<NativeAudioState> {
  return player.initialize()
}

/** Load the stitched audiobook track, unless the request that asked for it was replaced. */
export function setNativeAudioSource(payload: NativeAudioSetSourcePayload, isCurrent?: IsCurrent): Promise<NativeAudioState> {
  return player.setSource(payload, isCurrent)
}

export function playNativeAudio(isCurrent?: IsCurrent): Promise<NativeAudioState> {
  return player.play(isCurrent)
}

export function pauseNativeAudio(isCurrent?: IsCurrent): Promise<NativeAudioState> {
  return player.pause(isCurrent)
}

export function seekNativeAudio(position: number, isCurrent?: IsCurrent): Promise<NativeAudioState> {
  return player.seek(position, isCurrent)
}

export function setNativeAudioRate(rate: number, isCurrent?: IsCurrent): Promise<NativeAudioState> {
  return player.setRate(rate, isCurrent)
}

export function getNativeAudioState(): Promise<NativeAudioState> {
  return player.getState()
}

/** Pause and rewind while keeping the background session (the plugin has no Stop). */
export function stopNativeAudio(): Promise<void> {
  return player.stop()
}

// Full disposal is teardown-only; normal Stop must preserve background session setup.
export function disposeNativeAudio(): Promise<void> {
  return player.dispose()
}

// For erasing app data. Dispose re-persists the playback checkpoint, which names the
// audiobook, so it must be cleared afterward or that trace survives the erase. On iOS,
// dispose also drops hard links that keep erased audio bytes on disk.
export function forgetNativeAudio(): Promise<void> {
  return player.dispose(() => import('tauri-plugin-native-audio-api').then(plugin => plugin.clearProgressCheckpoint()))
}

export type { NativeAudioState }

/**
 * The command set useTtsPlayer drives on a remote or platform player. This module
 * and `src/cast/castAudio.ts` both provide it, so one player branch serves both.
 */
export interface RemoteAudio {
  initialize(): Promise<NativeAudioState>
  setSource(payload: NativeAudioSetSourcePayload, isCurrent?: IsCurrent): Promise<NativeAudioState>
  play(isCurrent?: IsCurrent): Promise<NativeAudioState>
  pause(isCurrent?: IsCurrent): Promise<NativeAudioState>
  seek(position: number, isCurrent?: IsCurrent): Promise<NativeAudioState>
  setRate(rate: number, isCurrent?: IsCurrent): Promise<NativeAudioState>
  getState(): Promise<NativeAudioState>
  stop(): Promise<void>
  dispose(): Promise<void>
}

export const nativeMobileAudio: RemoteAudio = {
  initialize: initializeNativeAudio,
  setSource: setNativeAudioSource,
  play: playNativeAudio,
  pause: pauseNativeAudio,
  seek: seekNativeAudio,
  setRate: setNativeAudioRate,
  getState: getNativeAudioState,
  stop: stopNativeAudio,
  dispose: disposeNativeAudio,
}
