// The TV background choice from the cast menu: the app's dot wave on or off,
// and whether it drifts. Kept on this computer and sent to the TV with every
// text window (as `wave`), so it applies to the current and future casts.
import { useSyncExternalStore } from 'react'

export interface TvBackground {
  show: boolean
  animate: boolean
}

/** What the receiver draws: a drifting wave, a still wave, or none. */
export type TvWave = 'moving' | 'still' | 'off'

const STORAGE_KEY = 'papercut.cast.tvBackground.v1'
const listeners = new Set<() => void>()
let current: TvBackground | null = null

/**
 * Reads the saved choice once. Default: wave shown, drifting unless the user
 * asked their system for reduced motion.
 *
 * Example: nothing saved + reduced motion → `{ show: true, animate: false }`.
 */
function load(): TvBackground {
  const fallback = {
    show: true,
    animate: !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches,
  }
  try {
    const saved = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null') as Partial<TvBackground> | null
    return {
      show: typeof saved?.show === 'boolean' ? saved.show : fallback.show,
      animate: typeof saved?.animate === 'boolean' ? saved.animate : fallback.animate,
    }
  } catch {
    return fallback
  }
}

/** The current choice (loaded on first use). */
export function getTvBackground(): TvBackground {
  current ??= load()
  return current
}

/**
 * Changes part of the choice, saves it and notifies subscribers; castAudio
 * then resends the TV's text window on its next poll.
 *
 * Example: `setTvBackground({ animate: false })` keeps `show` as it was.
 */
export function setTvBackground(change: Partial<TvBackground>): void {
  current = {
    ...getTvBackground(),
    ...change,
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(current))
  } catch {
    // Non-critical preference persistence can fail in restricted previews.
  }
  listeners.forEach((listener) => listener())
}

/** The choice as the receiver's `wave` field. */
export function tvWave(): TvWave {
  const { show, animate } = getTvBackground()
  if (!show) {
    return 'off'
  }
  return animate ? 'moving' : 'still'
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** React view of the choice for the cast menu switches. */
export function useTvBackground(): TvBackground {
  return useSyncExternalStore(subscribe, getTvBackground)
}

/** Forgets the loaded choice so each test starts from storage. */
export function resetTvBackgroundForTests(): void {
  current = null
}
