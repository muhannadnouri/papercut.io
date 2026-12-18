// @vitest-environment jsdom
// The cast session store without React: connect timeout, stale polls, and the
// change events the player uses to move playback between this device and the TV.
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import {
  castApi,
  type CastState,
} from './castApi'
import {
  connectCast,
  disconnectCast,
  onCastChange,
  rejoinCast,
  resetCastSessionForTests,
  startCastDiscovery,
  stopCastDiscovery,
  clearRejoined,
  isRejoined,
  useCastSession,
} from './useCastSession'

vi.mock('./castApi', () => ({
  castApi: {
    connect: vi.fn(),
    disconnect: vi.fn(),
    getState: vi.fn(),
    discoverStart: vi.fn(),
    discoverStatus: vi.fn(),
    discoverStop: vi.fn(),
  },
}))
vi.mock('react', async importOriginal => ({
  ...await importOriginal<typeof import('react')>(),
  // Read the store directly: the hook's only job is to return the snapshot.
  useSyncExternalStore: (_subscribe: unknown, snapshot: () => unknown) => snapshot(),
}))

const tv1 = {
  id: 'tv1',
  name: 'Living Room TV',
  model: 'Chromecast',
}
const tv2 = {
  ...tv1,
  id: 'tv2',
  name: 'Bedroom TV',
}
const session = (connected: boolean, error: string | null = null, ended = false) => ({
  connected,
  error,
  ended,
}) as unknown as CastState
let changes: string[]

beforeEach(() => {
  vi.useFakeTimers()
  vi.mocked(castApi.connect).mockResolvedValue()
  vi.mocked(castApi.disconnect).mockResolvedValue()
  vi.mocked(castApi.getState).mockResolvedValue(session(true))
  changes = []
  onCastChange(change => changes.push(change))
})

afterEach(() => {
  resetCastSessionForTests()
  vi.clearAllMocks()
  vi.useRealTimers()
})

it('gives up and releases the device when the TV never runs Papercut within 20 s', async () => {
  vi.mocked(castApi.getState).mockResolvedValue(session(false))
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(19_000)
  expect(useCastSession().phase).toBe('connecting')
  expect(castApi.disconnect).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(2_000)
  expect(useCastSession()).toMatchObject({
    phase: 'error',
    error: 'connect',
  })
  expect(castApi.disconnect).toHaveBeenCalledOnce()
  expect(changes).toEqual([])
})

it('ignores a late answer from an earlier session after switching devices', async () => {
  let answerOld!: (state: CastState) => void
  vi.mocked(castApi.getState).mockReturnValueOnce(new Promise(resolve => {
    answerOld = resolve
  }))
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(1_000)
  await connectCast(tv2)
  await vi.advanceTimersByTimeAsync(1_000)
  answerOld(session(false, 'Another app took over the Cast device'))
  await vi.advanceTimersByTimeAsync(0)
  expect(useCastSession()).toMatchObject({
    phase: 'connected',
    device: tv2,
    error: null,
  })
  expect(castApi.disconnect).not.toHaveBeenCalled()
  expect(changes).toEqual(['started'])
})

it('tells the player when casting starts, is stopped, and is lost', async () => {
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(1_000)
  await disconnectCast()
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(1_000)
  vi.mocked(castApi.getState).mockResolvedValue(session(true, 'Connection lost'))
  await vi.advanceTimersByTimeAsync(1_000)
  expect(changes).toEqual(['started', 'stopped', 'started', 'lost'])
  expect(useCastSession()).toMatchObject({
    phase: 'error',
    error: 'lost',
  })
})

it('ends quietly when Stop was pressed in the Android notification', async () => {
  await connectCast(tv1)
  expect(castApi.connect).toHaveBeenCalledWith('tv1', {
    title: 'Casting to Living Room TV',
    stop: 'Stop',
    channel: 'Casting',
  }, false)
  await vi.advanceTimersByTimeAsync(1_000)
  vi.mocked(castApi.getState).mockResolvedValue(session(false, null, true))
  await vi.advanceTimersByTimeAsync(1_000)
  expect(useCastSession()).toMatchObject({
    phase: 'off',
    error: null,
  })
  expect(castApi.disconnect).toHaveBeenCalledOnce()
  expect(changes).toEqual(['started', 'stopped'])
})

it('reports a refused connect without claiming casting started', async () => {
  vi.mocked(castApi.connect).mockRejectedValue('That Cast device is no longer available. Search again.')
  await connectCast(tv1)
  expect(useCastSession()).toMatchObject({
    phase: 'error',
    error: 'connect',
  })
  await vi.advanceTimersByTimeAsync(5_000)
  expect(castApi.getState).not.toHaveBeenCalled()
  expect(changes).toEqual([])
})

it('drops a search reply that arrives after its picker closed', async () => {
  let late!: (found: { status: 'searching',
    devices: typeof tv1[] }) => void
  vi.mocked(castApi.discoverStart)
    .mockReturnValueOnce(new Promise(resolve => {
      late = resolve
    }))
    .mockResolvedValueOnce({
      status: 'searching',
      devices: [tv2],
    })
  vi.mocked(castApi.discoverStatus).mockResolvedValue({
    status: 'searching',
    devices: [tv2],
  })
  vi.mocked(castApi.discoverStop).mockResolvedValue()
  startCastDiscovery()
  await vi.advanceTimersByTimeAsync(0)
  stopCastDiscovery()
  startCastDiscovery()
  await vi.advanceTimersByTimeAsync(0)
  late({
    status: 'searching',
    devices: [tv1],
  })
  await vi.advanceTimersByTimeAsync(0)
  expect(useCastSession().discovery?.devices).toEqual([tv2])
  // Only the open picker's search keeps polling: one status call per second.
  await vi.advanceTimersByTimeAsync(1000)
  expect(castApi.discoverStatus).toHaveBeenCalledOnce()
  stopCastDiscovery()
})

it('finds the TV it left playing on its own again, once, and gives up quietly', async () => {
  const found = {
    status: 'searching' as const,
    devices: [tv1],
  }
  vi.mocked(castApi.discoverStart).mockResolvedValue(found)
  vi.mocked(castApi.discoverStop).mockResolvedValue()
  const reopen = async () => {
    resetCastSessionForTests()
    vi.clearAllMocks()
    rejoinCast()
    await vi.advanceTimersByTimeAsync(2000)
  }
  const held = {
    ...session(true),
    held: true,
    sending: false,
  }
  vi.mocked(castApi.getState).mockResolvedValue(held)
  await reopen()
  expect(castApi.discoverStart).not.toHaveBeenCalled()

  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(1000)
  expect(useCastSession()).toMatchObject({
    phase: 'connected',
    held: true,
  })
  await reopen()
  expect(castApi.connect).toHaveBeenCalledWith('tv1', expect.anything(), true)
  expect(castApi.discoverStop).toHaveBeenCalled()
  expect(useCastSession().phase).toBe('connected')
  expect(isRejoined()).toBe(true)
  clearRejoined()
  expect(isRejoined()).toBe(false)

  // Opening and closing the picker does not end the search.
  vi.mocked(castApi.discoverStatus).mockResolvedValue(found)
  vi.mocked(castApi.discoverStart).mockResolvedValue({
    status: 'searching',
    devices: [],
  })
  resetCastSessionForTests()
  vi.clearAllMocks()
  rejoinCast()
  startCastDiscovery()
  await vi.advanceTimersByTimeAsync(0)
  stopCastDiscovery()
  expect(castApi.discoverStop).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(3000)
  expect(useCastSession().phase).toBe('connected')
  expect(castApi.discoverStop).toHaveBeenCalledOnce()
  vi.mocked(castApi.discoverStart).mockResolvedValue(found)

  // The TV no longer runs Papercut: no error, and not tried again.
  vi.mocked(castApi.getState).mockResolvedValue(session(false, 'not running'))
  await reopen()
  expect(useCastSession()).toMatchObject({
    phase: 'off',
    error: null,
  })
  await reopen()
  expect(castApi.discoverStart).not.toHaveBeenCalled()
})

it('forgets the TV once casting is stopped', async () => {
  vi.mocked(castApi.getState).mockResolvedValue({
    ...session(true),
    held: true,
  })
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(1000)
  await disconnectCast()
  resetCastSessionForTests()
  vi.clearAllMocks()
  rejoinCast()
  await vi.advanceTimersByTimeAsync(2000)
  expect(castApi.discoverStart).not.toHaveBeenCalled()
})

it('finishes Connecting when status IPC keeps rejecting', async () => {
  vi.mocked(castApi.getState).mockRejectedValue(new Error('Status unavailable'))
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(20_000)
  expect(useCastSession()).toMatchObject({
    phase: 'error',
    error: 'connect',
  })
  expect(castApi.disconnect).toHaveBeenCalledOnce()
  const polls = vi.mocked(castApi.getState).mock.calls.length
  await vi.advanceTimersByTimeAsync(5_000)
  expect(castApi.getState).toHaveBeenCalledTimes(polls)
})

it('recovers from a temporary status error and clears the connection deadline', async () => {
  vi.mocked(castApi.getState).mockRejectedValueOnce(new Error('Status unavailable'))
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(25_000)
  expect(useCastSession().phase).toBe('connected')
  expect(changes).toEqual(['started'])
  expect(castApi.disconnect).not.toHaveBeenCalled()
})

it('times out a stalled status read and ignores success when it eventually arrives', async () => {
  let finishPoll!: (value: CastState) => void
  vi.mocked(castApi.getState).mockReturnValueOnce(new Promise(resolve => {
    finishPoll = resolve
  }))
  await connectCast(tv1)
  await vi.advanceTimersByTimeAsync(20_000)
  expect(useCastSession().phase).toBe('error')
  expect(castApi.disconnect).toHaveBeenCalledOnce()
  finishPoll(session(true))
  await vi.advanceTimersByTimeAsync(1_000)
  expect(useCastSession().phase).toBe('error')
  expect(changes).toEqual([])
  expect(castApi.getState).toHaveBeenCalledOnce()
})
