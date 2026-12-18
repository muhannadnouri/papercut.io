// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { castApi } from './castApi'
import { CastButton } from './CastButton'
import {
  onCastChange,
  resetCastSessionForTests,
} from './useCastSession'
import {
  getTvBackground,
  resetTvBackgroundForTests,
} from './tvBackground'

vi.mock('./castApi', () => ({
  castApi: {
    discoverStart: vi.fn(),
    discoverStatus: vi.fn(),
    discoverStop: vi.fn(),
    connect: vi.fn(),
    disconnect: vi.fn(),
    getState: vi.fn(),
  },
}))
vi.mock('react-i18next', async importOriginal => ({
  ...await importOriginal<typeof import('react-i18next')>(),
  useTranslation: () => ({ t: (key: string, options?: { device?: string }) => options?.device ? `${key}:${options.device}` : key }),
}))
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const tv = {
  id: 'tv1',
  name: 'Living Room TV',
  model: 'Chromecast',
}
let connected = false
let unmount: () => void

async function render(canCast = true) {
  const host = document.createElement('div')
  document.body.append(host)
  const root = createRoot(host)
  const update = (ready: boolean) => act(async () => root.render(<CastButton canCast={ready} />))
  await update(canCast)
  unmount = () => act(() => root.unmount())
  return update
}
const button = () => document.querySelector<HTMLButtonElement>('.cast-button')!
const dialog = () => document.querySelector<HTMLElement>('.cast-panel')
const tick = (ms: number) => act(async () => {
  await vi.advanceTimersByTimeAsync(ms)
})
const press = (element: HTMLElement) => act(async () => {
  element.click()
})

beforeEach(() => {
  vi.useFakeTimers()
  vi.resetAllMocks()
  resetCastSessionForTests()
  window.localStorage.clear()
  resetTvBackgroundForTests()
  connected = false
  vi.mocked(castApi.discoverStart).mockResolvedValue({
    status: 'searching',
    devices: [tv],
  })
  vi.mocked(castApi.discoverStatus).mockResolvedValue({
    status: 'searching',
    devices: [tv],
  })
  vi.mocked(castApi.discoverStop).mockResolvedValue()
  vi.mocked(castApi.connect).mockResolvedValue()
  vi.mocked(castApi.disconnect).mockResolvedValue()
  vi.mocked(castApi.getState).mockImplementation(async () => ({
    status: 'idle',
    currentTime: 0,
    duration: 0,
    isPlaying: false,
    buffering: false,
    rate: 1,
    connected,
    ended: false,
    held: false,
    sending: false,
  }))
})
afterEach(() => {
  unmount?.()
  vi.useRealTimers()
  document.body.replaceChildren()
})

it('finds devices only while open, connects, announces progress and stops', async () => {
  const changes = vi.fn()
  onCastChange(changes)
  await render()
  expect(button().getAttribute('aria-label')).toBe('cast.title')
  expect(castApi.discoverStart).not.toHaveBeenCalled()

  await press(button())
  await tick(0)
  expect(castApi.discoverStart).toHaveBeenCalledOnce()
  expect(dialog()?.textContent).toContain('cast.privacy')
  const device = [...document.querySelectorAll<HTMLElement>('.cast-device')]
  expect(device.map(element => element.textContent)).toEqual(['Living Room TVChromecast'])

  await press(device[0])
  await tick(0)
  expect(castApi.connect).toHaveBeenCalledWith('tv1', expect.objectContaining({ stop: 'Stop' }), false)
  expect(dialog()).toBeNull()
  expect(castApi.discoverStop).toHaveBeenCalled()
  expect(button().getAttribute('aria-label')).toBe('cast.connecting:Living Room TV')
  expect(document.querySelector('[role="status"]')?.textContent).toBe('cast.connecting:Living Room TV')

  connected = true
  await tick(1000)
  expect(button().getAttribute('aria-label')).toBe('cast.connected:Living Room TV')
  expect(changes).toHaveBeenCalledWith('started')

  await press(button())
  const stop = [...document.querySelectorAll<HTMLElement>('.cast-action')].find(element => element.textContent === 'cast.stop')!
  await press(stop)
  expect(castApi.disconnect).toHaveBeenCalled()
  expect(changes).toHaveBeenLastCalledWith('stopped')
  expect(button().getAttribute('aria-label')).toBe('cast.title')
})

it('hides Cast until playable audio is available and closes discovery if it becomes unavailable', async () => {
  const update = await render(false)
  expect(button()).toBeNull()
  expect(castApi.discoverStart).not.toHaveBeenCalled()

  await update(true)
  await press(button())
  await tick(0)
  expect(document.querySelector('.cast-device')).not.toBeNull()

  await update(false)
  expect(button()).toBeNull()
  expect(dialog()).toBeNull()
  expect(castApi.discoverStop).toHaveBeenCalled()

  await update(true)
  expect(button()).not.toBeNull()
  expect(dialog()).toBeNull()
})

it('keeps the existing Cast session controllable when the current document has no playable audio', async () => {
  const update = await render()
  await press(button())
  await tick(0)
  await press(document.querySelector<HTMLElement>('.cast-device')!)

  await update(false)
  expect(button().getAttribute('aria-label')).toBe('cast.connecting:Living Room TV')
  connected = true
  await tick(1000)
  expect(button().getAttribute('aria-label')).toBe('cast.connected:Living Room TV')

  await press(button())
  await press(document.querySelector<HTMLElement>('.cast-action-stop')!)
  expect(castApi.disconnect).toHaveBeenCalled()
  expect(button()).toBeNull()
})

it('reports a lost session and offers to try again', async () => {
  const changes = vi.fn()
  onCastChange(changes)
  await render()
  await press(button())
  await tick(0)
  await press(document.querySelector<HTMLElement>('.cast-device')!)
  connected = true
  await tick(1000)
  vi.mocked(castApi.getState).mockResolvedValue(null)
  await tick(1000)
  expect(changes).toHaveBeenLastCalledWith('lost')
  expect(button().getAttribute('aria-label')).toBe('cast.button.error')
  expect(document.querySelector('[role="status"]')?.textContent).toBe('cast.errorLost:Living Room TV')
  await press(button())
  const retry = [...document.querySelectorAll<HTMLElement>('.cast-action')].find(element => element.textContent === 'cast.retry')!
  // The search restarted empty when the picker reopened: wait to find the TV again.
  await press(retry)
  expect(castApi.connect).toHaveBeenCalledTimes(1)
  expect(dialog()?.textContent).toContain('cast.searching')
  await tick(0)
  expect(castApi.connect).toHaveBeenCalledTimes(2)
})

it('keeps Retry when the search fails after a failed connect', async () => {
  vi.mocked(castApi.connect).mockRejectedValueOnce(new Error('refused'))
  await render()
  await press(button())
  await tick(0)
  await press(document.querySelector<HTMLElement>('.cast-device')!)
  vi.mocked(castApi.discoverStart).mockRejectedValueOnce(new Error('no mDNS'))
  await press(button())
  await tick(0)
  expect(dialog()?.textContent).toContain('cast.errorConnect:Living Room TV')
  expect(dialog()?.textContent).toContain('cast.retry')
})

it('still lists the devices it found when the search hits its record limit', async () => {
  vi.mocked(castApi.discoverStart).mockResolvedValue({
    status: 'limited',
    devices: [tv],
  })
  await render()
  await press(button())
  await tick(0)
  expect(document.querySelector('.cast-device')?.textContent).toContain('Living Room TV')
  expect(dialog()?.textContent).not.toContain('cast.discoveryFailed')
})

it('closes on Escape and returns focus to the button', async () => {
  await render()
  button().focus()
  await press(button())
  expect(dialog()).not.toBeNull()
  await tick(50)
  expect(dialog()?.contains(document.activeElement)).toBe(true)
  await act(async () => {
    document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
    }))
  })
  // react-aria restores focus on the next animation frame
  await tick(50)
  expect(dialog()).toBeNull()
  expect(document.activeElement).toBe(button())
})

it('turns the TV background off, which disables and clears the animation switch', async () => {
  await render()
  await press(button())
  const [show, animate] = document.querySelectorAll<HTMLInputElement>('.cast-settings input[role="switch"]')
  expect(show.checked).toBe(true)
  expect(animate.checked).toBe(true)
  await press(show)
  expect(getTvBackground().show).toBe(false)
  expect(animate.disabled).toBe(true)
  expect(animate.checked).toBe(false)
  expect(JSON.parse(window.localStorage.getItem('papercut.cast.tvBackground.v1')!)).toEqual({
    show: false,
    animate: true,
  })
})

it('shows on phones', async () => {
  const agent = vi.spyOn(navigator, 'userAgent', 'get')
  try {
    agent.mockReturnValue('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148')
    await render()
    expect(document.querySelector('button')).not.toBeNull()
  } finally {
    agent.mockRestore()
  }
})
