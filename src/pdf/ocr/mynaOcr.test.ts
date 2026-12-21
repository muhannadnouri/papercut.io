// @vitest-environment jsdom
import {
  act,
  createElement,
  useLayoutEffect,
} from 'react'
import { createRoot } from 'react-dom/client'
import { useMynaModel } from './useMynaModel'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { createNativeMynaPdfOcrEngine } from './mynaOcr'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    id = 42
  },
}))

it('uses the native recognition version and closes without waiting for model opening', async () => {
  const version = {
    modelRevision: 'revision-from-native',
    layoutVersion: 2,
  }
  let finish: (info: typeof version) => void = () => {}
  const open = new Promise<typeof version>(resolve => {
    finish = resolve
  })
  vi.mocked(invoke).mockImplementation(command => command === 'myna_ocr_start' ? open as never : Promise.resolve() as never)
  const engine = createNativeMynaPdfOcrEngine()
  const loading = engine.start?.()
  await engine.close()
  expect(invoke).toHaveBeenCalledTimes(2)
  const job = vi.mocked(invoke).mock.calls[0][1]
  expect(invoke).toHaveBeenLastCalledWith('myna_ocr_close', job)
  finish(version)
  await loading
  expect(engine.modelRevision).toBe(version.modelRevision)
  expect(engine.layoutVersion).toBe(version.layoutVersion)
})

it('delivers an immediate cancel once the native download has registered its channel', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const root = createRoot(document.createElement('div'))
  let model!: ReturnType<typeof useMynaModel>
  function Fixture() {
    const current = useMynaModel(false)
    useLayoutEffect(() => {
      model = current
    })
    return null
  }
  let finish!: () => void
  const pending = new Promise<void>(resolve => {
    finish = resolve
  })
  const ipc = vi.mocked(invoke).mockReset().mockResolvedValue(undefined)
  ipc.mockReturnValueOnce(pending)
  try {
    await act(async () => root.render(createElement(Fixture)))
    let installing!: Promise<void>
    await act(async () => {
      installing = model.mutate('install')
      await model.cancel()
    })
    expect(ipc).toHaveBeenCalledTimes(1)
    const { progress } = ipc.mock.calls[0][1] as { progress: { onmessage: (value: { percent: number }) => void } }
    await act(async () => {
      progress.onmessage({ percent: 0 })
      progress.onmessage({ percent: 1 })
    })
    expect(ipc).toHaveBeenCalledTimes(2)
    expect(ipc).toHaveBeenLastCalledWith('myna_ocr_cancel_install', { channelId: 42 })
    await act(async () => {
      finish()
      await installing
    })
    expect(model.stopping).toBe(false)
  } finally {
    await act(async () => root.unmount())
    vi.unstubAllGlobals()
  }
})

it('recovers after a failed Myna status check without restarting', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const root = createRoot(document.createElement('div'))
  let model!: ReturnType<typeof useMynaModel>
  function Fixture() {
    const current = useMynaModel(true)
    useLayoutEffect(() => {
      model = current
    })
    return null
  }
  vi.mocked(invoke).mockReset().mockRejectedValueOnce('unavailable').mockResolvedValueOnce({ installed: true })
  try {
    await act(async () => root.render(createElement(Fixture)))
    expect(model.status).toBeNull()
    await act(async () => model.refresh())
    expect(model.status?.installed).toBe(true)
  } finally {
    await act(async () => root.unmount())
    vi.unstubAllGlobals()
  }
})
