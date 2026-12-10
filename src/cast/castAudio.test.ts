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
import {
  clearRejoined,
  isRejoined,
} from './useCastSession'

vi.mock('./useCastSession', () => ({
  isRejoined: vi.fn(),
  clearRejoined: vi.fn(),
}))

vi.mock('./castApi', () => ({
  castApi: {
    load: vi.fn(),
    play: vi.fn(),
    pause: vi.fn(),
    seek: vi.fn(),
    setRate: vi.fn(),
    setReader: vi.fn(),
    setLook: vi.fn(),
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
    ended: false,
    held: false,
    sending: false,
  }
  vi.mocked(castApi.getState).mockImplementation(async () => device)
  vi.mocked(castApi.load).mockResolvedValue()
  vi.mocked(castApi.setReader).mockResolvedValue()
  vi.mocked(castApi.setLook).mockResolvedValue()
  vi.mocked(castApi.setRate).mockResolvedValue()
  vi.mocked(isRejoined).mockReturnValue(false)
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
    expect(castApi.load).toHaveBeenCalledExactlyOnceWith(playback.audioUrl, 'Book', 12, false)
    expect(played.status).toBe('loading')
    await castAudio.play()
    expect(castApi.play).toHaveBeenCalledOnce()
  })

  it('keeps taking over the TV until a load succeeds', async () => {
    vi.mocked(isRejoined).mockReturnValue(true)
    vi.mocked(castApi.load).mockRejectedValueOnce(new Error('no network'))
    await castAudio.setSource({ src: playback.audioUrl })
    await expect(castAudio.play()).rejects.toThrow()
    expect(clearRejoined).not.toHaveBeenCalled()
    await castAudio.play()
    expect(castApi.load).toHaveBeenLastCalledWith(playback.audioUrl, '', 0, true)
    expect(clearRejoined).toHaveBeenCalledOnce()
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

  it('hands the book text and look to Rust right before its LOAD', async () => {
    window.localStorage.clear()
    resetTvBackgroundForTests()
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.getState()
    expect(castApi.setReader).not.toHaveBeenCalled()
    await castAudio.play()
    expect(castApi.setReader).toHaveBeenCalledExactlyOnceWith([0, 1, 2].map(i => ({
      startSec: i * 10,
      durationSec: 10,
      text: 'Text ' + i,
    })))
    expect(castApi.setLook).toHaveBeenCalledExactlyOnceWith({
      theme: 'dark',
      wave: 'moving',
    })
    const order = (fn: unknown) => vi.mocked(fn as () => void).mock.invocationCallOrder[0]
    expect(order(castApi.setReader)).toBeLessThan(order(castApi.load))
  })

  it('still loads when Rust refuses the text, so audio plays without it', async () => {
    vi.mocked(castApi.setReader).mockRejectedValue('The audiobook is too long to show on the TV')
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.play()
    expect(castApi.load).toHaveBeenCalledOnce()
  })

  it('passes theme and TV background changes on once, so the TV follows', async () => {
    window.localStorage.clear()
    resetTvBackgroundForTests()
    castAudio.setReader(playback, chunks)
    await castAudio.setSource({ src: playback.audioUrl })
    await castAudio.play()
    await castAudio.getState()
    expect(castApi.setLook).toHaveBeenCalledOnce()
    document.documentElement.dataset.theme = 'light'
    try {
      await castAudio.getState()
      await castAudio.getState()
      expect(castApi.setLook).toHaveBeenCalledTimes(2)
      expect(castApi.setLook).toHaveBeenLastCalledWith({
        theme: 'light',
        wave: 'moving',
      })
      setTvBackground({ show: false })
      await castAudio.getState()
      expect(castApi.setLook).toHaveBeenLastCalledWith({
        theme: 'light',
        wave: 'off',
      })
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
