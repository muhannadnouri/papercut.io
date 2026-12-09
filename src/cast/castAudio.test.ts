// @vitest-environment jsdom
import {
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import type { NativeAudiobookPlayback } from '../tts/api/nativeTts'
import {
  castApi,
  type CastState,
} from './castApi'
import {
  resetTvBackgroundForTests,
  setTvBackground,
} from './tvBackground'
import { castAudio } from './castAudio'

vi.mock('./castApi', () => ({
  castApi: {
    load: vi.fn(),
    play: vi.fn(),
    pause: vi.fn(),
    seek: vi.fn(),
    setRate: vi.fn(),
    send: vi.fn(),
    getState: vi.fn(),
  },
}))

const playback = {
  title: 'Book',
  audioUrl: 'file:///books/a/playback.wav',
  audioDurationSec: 30,
  wavBytes: 1,
  chunks: [0, 1, 2].map(index => ({
    index,
    chunkId: 'c' + index,
    startSec: index * 10,
    durationSec: 10,
  })),
} satisfies NativeAudiobookPlayback
const chunks = [0, 1, 2].map(i => ({
  id: 'c' + i,
  text: 'Text ' + i,
}))
let device: CastState
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

beforeEach(async () => {
  vi.resetAllMocks()
  device = {
    status: 'loading',
    currentTime: 0,
    duration: 0,
    isPlaying: false,
    buffering: false,
    rate: 1,
    connected: true,
    reader: false,
    need: null,
  }
  vi.mocked(castApi.getState).mockImplementation(async () => device)
  vi.mocked(castApi.load).mockResolvedValue()
  vi.mocked(castApi.send).mockResolvedValue()
  vi.mocked(castApi.setRate).mockResolvedValue()
  await castAudio.dispose()
})

describe('cast audio', () => {
  it('loads at the position chosen before play, so the TV never starts from 0', async () => {
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({
      src: playback.audioUrl,
      title: 'Book',
    })
    await castAudio.setRate(1.5)
    await castAudio.seek(12)
    expect(castApi.seek).not.toHaveBeenCalled()
    expect(castApi.setRate).not.toHaveBeenCalled()
    const played = await castAudio.play()
    expect(castApi.load).toHaveBeenCalledExactlyOnceWith(playback.audioUrl, 'Book', 12)
    expect(played.status).toBe('loading')
    await castAudio.play()
    expect(castApi.play).toHaveBeenCalledOnce()
  })

  it('applies the wanted rate once the device has media', async () => {
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.setRate(1.5)
    await castAudio.play()
    await castAudio.getState()
    expect(castApi.setRate).not.toHaveBeenCalled()
    device = {
      ...device,
      status: 'playing',
      isPlaying: true,
      duration: 30,
    }
    await castAudio.getState()
    expect(castApi.setRate).toHaveBeenCalledWith(1.5)
  })

  it('holds the first window until its LOAD, since LOAD wipes the receiver text', async () => {
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    // Connected while paused: the receiver is ready and idle before any LOAD.
    device = {
      ...device,
      status: 'idle',
      reader: true,
    }
    await castAudio.getState()
    expect(castApi.send).not.toHaveBeenCalled()
    await castAudio.play()
    await castAudio.getState()
    await flush()
    expect(castApi.send).toHaveBeenCalledOnce()
  })

  it('sends the first window when the receiver is ready, then answers each need once', async () => {
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.play()
    device = {
      ...device,
      status: 'playing',
      isPlaying: true,
      currentTime: 14,
      reader: true,
    }
    await castAudio.getState()
    await flush()
    const first = JSON.parse(vi.mocked(castApi.send).mock.calls[0][0])
    expect(first).toMatchObject({
      from: 1,
      total: 3,
    })
    expect(first.chunks[0]).toEqual({
      i: 1,
      startSec: 10,
      durationSec: 10,
      text: 'Text 1',
    })
    device = {
      ...device,
      need: {
        seq: 1,
        session: first.session,
        from: null,
        atSec: 25,
      },
    }
    await castAudio.getState()
    await castAudio.getState()
    expect(castApi.send).toHaveBeenCalledTimes(2)
    expect(JSON.parse(vi.mocked(castApi.send).mock.calls[1][0]).from).toBe(2)
    device = {
      ...device,
      need: {
        seq: 2,
        session: 'someone-else',
        from: 0,
        atSec: null,
      },
    }
    await castAudio.getState()
    expect(castApi.send).toHaveBeenCalledTimes(2)
  })

  it('resends the window when the app theme or TV background changes, so the TV follows', async () => {
    window.localStorage.clear()
    resetTvBackgroundForTests()
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.play()
    device = {
      ...device,
      status: 'playing',
      isPlaying: true,
      currentTime: 14,
      reader: true,
    }
    await castAudio.getState()
    expect(JSON.parse(vi.mocked(castApi.send).mock.calls[0][0])).toMatchObject({
      theme: 'dark',
      wave: 'moving',
    })
    document.documentElement.dataset.theme = 'light'
    try {
      await castAudio.getState()
      await castAudio.getState()
      expect(castApi.send).toHaveBeenCalledTimes(2)
      expect(JSON.parse(vi.mocked(castApi.send).mock.calls[1][0])).toMatchObject({
        theme: 'light',
        from: 1,
      })
      setTvBackground({ show: false })
      await castAudio.getState()
      expect(JSON.parse(vi.mocked(castApi.send).mock.calls[2][0]).wave).toBe('off')
    } finally {
      delete document.documentElement.dataset.theme
    }
  })

  it('treats stop after the session ended as done', async () => {
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.play()
    vi.mocked(castApi.pause).mockRejectedValue('Not casting')
    await expect(castAudio.stop()).resolves.toBeUndefined()
  })
})
