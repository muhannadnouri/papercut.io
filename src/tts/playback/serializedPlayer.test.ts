import {
  expect,
  it,
  vi,
} from 'vitest'
import {
  createSerializedPlayer,
  type PlayerBackend,
} from './serializedPlayer'

function backend(): PlayerBackend<string, string> {
  return {
    initialize: vi.fn().mockResolvedValue('ready'),
    setSource: vi.fn().mockResolvedValue('loaded'),
    play: vi.fn().mockResolvedValue('playing'),
    pause: vi.fn().mockResolvedValue('paused'),
    seekTo: vi.fn().mockResolvedValue('seeked'),
    setRate: vi.fn().mockResolvedValue('rated'),
    getState: vi.fn().mockResolvedValue('state'),
    dispose: vi.fn().mockResolvedValue(undefined),
  }
}

it('runs post-dispose cleanup even when disposal fails', async () => {
  const api = backend()
  vi.mocked(api.dispose).mockRejectedValueOnce(new Error('gone'))
  const after = vi.fn().mockResolvedValue(undefined)
  const player = createSerializedPlayer(async () => api)
  await expect(player.dispose(after)).rejects.toThrow('gone')
  expect(after).toHaveBeenCalledOnce()
  await expect(player.play()).resolves.toBe('playing')
})

it('shares initialization and retries after a failed attempt', async () => {
  const api = backend()
  vi.mocked(api.initialize).mockRejectedValueOnce(new Error('busy'))
  const player = createSerializedPlayer(async () => api)
  await expect(player.setSource('a.wav')).rejects.toThrow('busy')
  await expect(Promise.all([player.setSource('a.wav'), player.setSource('b.wav')])).resolves.toEqual(['loaded', 'loaded'])
  expect(api.initialize).toHaveBeenCalledTimes(2)
})
