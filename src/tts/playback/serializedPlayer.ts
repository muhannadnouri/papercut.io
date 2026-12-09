/**
 * The contract a remote or platform player exposes to `useTtsPlayer`: every call
 * resolves with the player's latest state. The native mobile audio plugin and the
 * Chromecast adapter both fit it.
 */
export interface PlayerBackend<State, Source> {
  initialize(): Promise<State>
  setSource(source: Source): Promise<State>
  play(): Promise<State>
  pause(): Promise<State>
  seekTo(position: number): Promise<State>
  setRate(rate: number): Promise<State>
  getState(): Promise<State>
  dispose(): Promise<unknown>
}

/** `isCurrent` returns false once the request that issued a command was replaced. */
export type IsCurrent = () => boolean

function superseded(): DOMException {
  return new DOMException('Superseded playback request', 'AbortError')
}

/**
 * Wraps one player backend so its commands run strictly one at a time.
 *
 * Why: platform and remote players mutate one shared session, and overlapping
 * play/seek/pause calls can resolve out of order. Flow: every command joins a
 * single promise chain; when its turn comes, an `isCurrent` check runs first so a
 * command from a replaced request is rejected with `AbortError` instead of
 * touching the player. A failed command never blocks the ones behind it.
 *
 * Initialization is shared: concurrent callers reuse one in-flight or successful
 * attempt, and a failed attempt is forgotten so a later play can retry.
 *
 * Example:
 * ```ts
 * const player = createSerializedPlayer(() => import('tauri-plugin-native-audio-api'))
 * await player.setSource({ src }, () => jobId === currentJob)
 * await player.play()
 * ```
 */
export function createSerializedPlayer<State, Source>(load: () => Promise<PlayerBackend<State, Source>>) {
  let initializePromise: Promise<State> | null = null
  let lifecyclePromise: Promise<void> = Promise.resolve()

  /** Queue `operation` behind every earlier command and return its result. */
  function run<T>(operation: (backend: PlayerBackend<State, Source>) => Promise<T>): Promise<T> {
    const result = lifecyclePromise.catch(() => {}).then(async () => operation(await load()))
    lifecyclePromise = result.then(() => undefined, () => undefined)
    return result
  }

  /** Queue a command that is skipped with `AbortError` if its request was replaced. */
  function guarded(operation: (backend: PlayerBackend<State, Source>) => Promise<State>, isCurrent?: IsCurrent): Promise<State> {
    return run(backend => {
      if (isCurrent && !isCurrent()) {
        throw superseded()
      }
      return operation(backend)
    })
  }

  /**
   * Share one initialization across callers. The identity check stops an older
   * rejected attempt from clearing a newer one started after disposal.
   */
  function initialize(): Promise<State> {
    if (initializePromise) {
      return initializePromise
    }
    const attempt = run(backend => backend.initialize())
    initializePromise = attempt
    void attempt.catch(() => {
      if (initializePromise === attempt) {
        initializePromise = null
      }
    })
    return attempt
  }

  /**
   * Full teardown. `after` runs in the same queue slot even if disposal fails, for
   * cleanup that must follow it (see `forgetNativeAudio`).
   */
  function dispose(after?: (backend: PlayerBackend<State, Source>) => Promise<unknown>): Promise<void> {
    initializePromise = null
    return run(async backend => {
      try {
        await backend.dispose()
      } finally {
        await after?.(backend)
      }
    })
  }

  return {
    initialize,
    /** Initialize if needed, then load `source` unless the request was replaced. */
    async setSource(source: Source, isCurrent?: IsCurrent): Promise<State> {
      await initialize()
      return guarded(backend => backend.setSource(source), isCurrent)
    },
    play: (isCurrent?: IsCurrent) => guarded(backend => backend.play(), isCurrent),
    pause: (isCurrent?: IsCurrent) => guarded(backend => backend.pause(), isCurrent),
    seek: (position: number, isCurrent?: IsCurrent) => guarded(backend => backend.seekTo(position), isCurrent),
    setRate: (rate: number, isCurrent?: IsCurrent) => guarded(backend => backend.setRate(rate), isCurrent),
    getState: () => run(backend => backend.getState()),
    /**
     * Stop without tearing down: pause and rewind, keeping the source and session
     * so background playback setup survives (players have no non-destructive Stop).
     */
    stop: () => run(async backend => {
      await backend.pause()
      await backend.seekTo(0)
    }),
    dispose,
    run,
  }
}
