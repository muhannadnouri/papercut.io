// The app's one cast session: device discovery, connect, disconnect, and the state
// the cast button shows. A small external store, so the player hook can read it
// without React (`isCasting`) and components subscribe with `useCastSession`.
import { useSyncExternalStore } from 'react'
import i18n from '../i18n'
import { logTtsDiagnostic } from '../tts/diagnostics/TtsDiagnostics'
import {
  castApi,
  type CastDevice,
  type CastDiscovery,
} from './castApi'

/** `off`: not casting. `connecting`: launching Papercut on the TV. `error`: see `error`. */
export type CastPhase = 'off' | 'connecting' | 'connected' | 'error'

/** Why a connect or session failed; the UI turns these into translated text. */
export type CastError = 'connect' | 'lost' | 'discovery' | 'unsupported'

export interface CastSessionState {
  phase: CastPhase
  device: CastDevice | null
  error: CastError | null
  /** Devices from the running search, or null when not searching. */
  discovery: CastDiscovery | null
  /** Retry is waiting for the search to find the device again (see `retryCast`). */
  retrying: boolean
  /** The TV plays from its own memory, so this app may sleep or leave. */
  held: boolean
  /** The book is being sent to the TV's memory: this app must stay awake. */
  sending: boolean
}

/** How casting changed, for the player to hand playback over. */
export type CastChange = 'started' | 'stopped' | 'lost'

const POLL_MS = 1000
const CONNECT_TIMEOUT_MS = 20_000
/** The TV that plays from its own memory, to find again if this app is closed. */
const DEVICE_KEY = 'papercut.cast.device.v1'
const REJOIN_TIMEOUT_MS = 15_000

let state: CastSessionState = {
  phase: 'off',
  device: null,
  error: null,
  discovery: null,
  retrying: false,
  held: false,
  sending: false,
}
const listeners = new Set<() => void>()
const changeListeners = new Set<(change: CastChange) => void>()
let discoveryTimer: number | null = null
let sessionTimer: number | null = null
let connectionDeadline: number | null = null
// Bumped by every discovery start and stop, so a reply from a closed picker's search is dropped.
let discoveryRun = 0
// Bumped by every connect/disconnect so a late poll from an older session is ignored.
let generation = 0
// Looking for the TV an earlier run of the app left playing (see `rejoinCast`).
let rejoining = false
// Back on that TV: the first playback takes over what it plays.
let rejoined = false
// The picker wants the search, apart from `rejoinCast`.
let pickerOpen = false

function setState(next: Partial<CastSessionState>) {
  const wasCasting = state.phase === 'connected'
  state = {
    ...state,
    ...next,
  }
  listeners.forEach(listener => listener())
  const casting = state.phase === 'connected'
  if (casting !== wasCasting) {
    const change: CastChange = casting ? 'started' : (state.error === 'lost' ? 'lost' : 'stopped')
    changeListeners.forEach(listener => listener(change))
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

const snapshot = () => state

/** True while a TV runs Papercut and should receive playback. */
export function isCasting(): boolean {
  return state.phase === 'connected'
}

/**
 * Calls `listener` when casting starts, is stopped by the user, or is lost, so the
 * player can move playback to the TV or back to this device at the same chunk.
 */
export function onCastChange(listener: (change: CastChange) => void): () => void {
  changeListeners.add(listener)
  return () => changeListeners.delete(listener)
}

/** Remembers the TV that plays on its own; `null` forgets it. */
function saveDevice(device: CastDevice | null): void {
  try {
    if (device) {
      window.localStorage.setItem(DEVICE_KEY, JSON.stringify(device))
    } else {
      window.localStorage.removeItem(DEVICE_KEY)
    }
  } catch {
    // Without storage the app cannot find the TV again by itself; casting still works.
  }
}

function savedDevice(): CastDevice | null {
  try {
    const saved = JSON.parse(window.localStorage.getItem(DEVICE_KEY) ?? 'null') as Partial<CastDevice> | null
    return typeof saved?.id === 'string' && typeof saved.name === 'string' ? saved as CastDevice : null
  } catch {
    return null
  }
}

/**
 * Finds the TV again after the app was closed while it played on its own. Quiet:
 * if it is gone or no longer plays Papercut, nothing happens and it is forgotten.
 * A phone that only slept needs none of this; its session reconnects in Rust.
 *
 * Example: app reopened → `rejoinCast()` → the button says "Casting to Den" → Play
 * on that book takes over at the TV's position.
 */
export function rejoinCast(): void {
  const device = savedDevice()
  if (!device || state.phase !== 'off' || rejoining) {
    return
  }
  rejoining = true
  setState({ device })
  search()
  window.setTimeout(() => {
    if (rejoining && state.phase === 'off') {
      rejoining = false
      saveDevice(null)
      releaseSearch()
    }
  }, REJOIN_TIMEOUT_MS)
}

/** Whether the next playback should take over what the TV plays, until `clearRejoined`. */
export function isRejoined(): boolean {
  return rejoined
}

/** A playback reached the TV, so later ones load as usual. */
export function clearRejoined(): void {
  rejoined = false
}

/** Searches for devices until `stopCastDiscovery`; the picker calls these on open/close. */
export function startCastDiscovery(): void {
  pickerOpen = true
  search()
}

/** The picker closed. A search for `rejoinCast` goes on. */
export function stopCastDiscovery(): void {
  pickerOpen = false
  if (state.retrying) {
    setState({ retrying: false })
  }
  releaseSearch()
}

/** Starts the one search, for the picker or `rejoinCast`. */
function search(): void {
  if (discoveryTimer !== null) {
    return
  }
  discoveryRun += 1
  const run = discoveryRun
  const poll = async (first: boolean) => {
    try {
      const found = first ? await castApi.discoverStart() : await castApi.discoverStatus()
      if (run !== discoveryRun) {
        return
      }
      setState({
        discovery: found,
        error: found?.status === 'unsupported' ? 'unsupported' : (state.error === 'discovery' ? null : state.error),
      })
      const done = !!found && found.status !== 'starting' && found.status !== 'searching'
      if (state.retrying && state.device && (done || found?.devices.some(d => d.id === state.device?.id))) {
        void connectCast(state.device)
      } else if (rejoining && state.phase === 'off' && found?.devices.some(d => d.id === state.device?.id)) {
        void connectCast(state.device!, true)
      }
    } catch (err) {
      if (run !== discoveryRun) {
        return
      }
      logTtsDiagnostic('[cast] discovery failed', { error: String(err) }, 'warn')
      // A failed connect or lost session keeps its Retry; the search error only shows otherwise.
      if (state.error !== 'connect' && state.error !== 'lost') {
        setState({ error: 'discovery' })
      }
    }
    if (run === discoveryRun) {
      discoveryTimer = window.setTimeout(() => void poll(false), POLL_MS)
    }
  }
  discoveryTimer = window.setTimeout(() => void poll(true), 0)
}

/** Ends the search once neither the picker nor `rejoinCast` needs it. */
function releaseSearch(): void {
  if (discoveryTimer === null || pickerOpen || (rejoining && state.phase === 'off')) {
    return
  }
  window.clearTimeout(discoveryTimer)
  discoveryTimer = null
  discoveryRun += 1
  setState({ discovery: null })
  void castApi.discoverStop().catch(() => {})
}

/** Ends casting with an error; without one when only looking for a TV (`rejoinCast`). */
function fail(error: CastError) {
  saveDevice(null)
  setState(rejoining ? { phase: 'off' } : {
    phase: 'error',
    error,
  })
  rejoining = false
}

function clearConnectionDeadline() {
  if (connectionDeadline !== null) {
    window.clearTimeout(connectionDeadline)
    connectionDeadline = null
  }
}

function endFailedSession(error: CastError) {
  stopWatching()
  void castApi.disconnect().catch(() => {})
  fail(error)
}

/**
 * The deadline starts once native admits the connection. It runs separately
 * from status polling so a rejected or stalled IPC can't hold Connecting open.
 */
function watchSession(current: number) {
  connectionDeadline = window.setTimeout(() => {
    if (current === generation && state.phase === 'connecting') {
      endFailedSession('connect')
    }
  }, CONNECT_TIMEOUT_MS)
  const poll = async () => {
    sessionTimer = null
    try {
      const session = await castApi.getState()
      if (current !== generation) {
        return
      }
      // Stopped from the Android notification while the app was away: no error.
      if (session?.ended) {
        void disconnectCast()
        return
      }
      if (!session || session.error) {
        const failed = state.phase === 'connecting' ? 'connect' : 'lost'
        logTtsDiagnostic('[cast] session ended', { error: session?.error ?? 'no session' }, 'warn')
        endFailedSession(failed)
        return
      }
      if (session.connected && state.phase === 'connecting') {
        clearConnectionDeadline()
        rejoined = rejoining
        rejoining = false
        setState({ phase: 'connected' })
      }
      if (session.held !== state.held || session.sending !== state.sending) {
        if (session.held) {
          saveDevice(state.device)
        }
        setState({
          held: session.held,
          sending: session.sending,
        })
      }
    } catch (err) {
      if (current === generation) {
        logTtsDiagnostic('[cast] session poll failed', { error: String(err) }, 'warn')
      }
    }
    if (current === generation) {
      sessionTimer = window.setTimeout(() => void poll(), POLL_MS)
    }
  }
  sessionTimer = window.setTimeout(() => void poll(), POLL_MS)
}

function stopWatching() {
  generation += 1
  clearConnectionDeadline()
  if (sessionTimer !== null) {
    window.clearTimeout(sessionTimer)
    sessionTimer = null
  }
}

/**
 * Starts casting to `device`, replacing any current session. With `rejoin` it only
 * joins Papercut already playing there (see `rejoinCast`).
 */
export async function connectCast(device: CastDevice, rejoin = false): Promise<void> {
  stopWatching()
  rejoining = rejoin
  rejoined = false
  const current = generation
  setState({
    phase: 'connecting',
    device,
    error: null,
    retrying: false,
    held: false,
    sending: false,
  })
  try {
    await castApi.connect(device.id, {
      title: i18n.t('cast.connected', { device: device.name }),
      stop: i18n.t('cast.stop'),
      channel: i18n.t('cast.notificationChannel'),
    }, rejoin)
    if (current === generation) {
      watchSession(current)
    }
  } catch (err) {
    logTtsDiagnostic('[cast] connect failed', { error: String(err) }, 'warn')
    if (current === generation) {
      fail('connect')
    }
  }
  if (rejoin) {
    releaseSearch()
  }
}

/**
 * Retries a failed or lost device. The search restarts empty each time the picker
 * opens, and `cast_connect` only accepts ids the running search found, so this
 * waits (`retrying`) until the device is found again or the search ends, then
 * connects. Example: Retry pressed right after reopening the picker → spinner,
 * then connect on the first search reply listing the TV.
 */
export function retryCast(device: CastDevice): void {
  if (state.discovery?.devices.some(found => found.id === device.id)) {
    void connectCast(device)
  } else {
    setState({ retrying: true })
  }
}

/** Stops casting: the TV stops and playback returns to this device. */
export async function disconnectCast(): Promise<void> {
  stopWatching()
  saveDevice(null)
  rejoining = false
  rejoined = false
  setState({
    phase: 'off',
    error: null,
  })
  await castApi.disconnect().catch((err: unknown) => {
    logTtsDiagnostic('[cast] disconnect failed', { error: String(err) }, 'warn')
  })
}

/** Clears an error so the button returns to its idle look. */
export function dismissCastError(): void {
  if (state.phase === 'error') {
    setState({
      phase: 'off',
      error: null,
      retrying: false,
    })
  }
}

/** React view of the session; re-renders on every change. */
export function useCastSession(): CastSessionState {
  return useSyncExternalStore(subscribe, snapshot)
}

/** Test-only: restore the initial state. */
export function resetCastSessionForTests(): void {
  stopWatching()
  if (discoveryTimer !== null) {
    window.clearTimeout(discoveryTimer)
    discoveryTimer = null
  }
  discoveryRun += 1
  state = {
    phase: 'off',
    device: null,
    error: null,
    discovery: null,
    retrying: false,
    held: false,
    sending: false,
  }
  rejoining = false
  rejoined = false
  pickerOpen = false
  listeners.clear()
  changeListeners.clear()
}
