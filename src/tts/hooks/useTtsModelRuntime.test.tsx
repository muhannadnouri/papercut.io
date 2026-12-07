// @vitest-environment jsdom
import {
  act,
  useLayoutEffect,
} from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { useTtsModelRuntime } from './useTtsModelRuntime'
import { VoiceDownloads } from '../components/VoiceDownloads'
import * as api from '../api/nativeTts'
import { FALLBACK_TTS_MODELS } from '../models'

vi.mock('../api/nativeTts', () => ({
  getNativeTtsCapabilities: vi.fn(),
  getNativeTtsModelStatus: vi.fn(),
  installNativeTtsModel: vi.fn(),
  listenNativeTtsModelInstallProgress: vi.fn(),
}))
vi.mock('../diagnostics/TtsDiagnostics', () => ({ logTtsDiagnostic: vi.fn() }))
vi.mock('../../i18n', () => ({ default: { t: (key: string) => key } }))
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'en' },
  }),
}))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

it('keeps a download across manager visits and only checks each shared archive once per visit', async () => {
  const [a, b, c] = FALLBACK_TTS_MODELS
  const models = [a, b, c].map((model, index) => ({
    ...model,
    storageKey: index === 2 ? 'separate' : 'shared',
  }))
  vi.mocked(api.getNativeTtsCapabilities).mockResolvedValue({
    available: true,
    backend: 'test',
    platform: 'linux',
    reason: '',
    models,
    defaultThreadCount: 1,
    maxThreadCount: 1,
  })
  const stored = new Set<string>()
  vi.mocked(api.getNativeTtsModelStatus).mockImplementation(async id => ({
    modelId: id,
    installSupported: true,
    runtimeInstalled: true,
    installed: stored.has(id),
    installing: false,
    sourceLabel: '',
    sourceUrl: '',
    sha256: '',
    archiveBytes: 100,
    installedBytes: 0,
    message: '',
    runtimeMessage: '',
  }))
  let emit!: (progress: api.NativeTtsModelInstallProgress) => void
  vi.mocked(api.listenNativeTtsModelInstallProgress).mockImplementation(async fn => {
    emit = fn
    return () => {}
  })
  let finish!: () => void
  vi.mocked(api.installNativeTtsModel).mockImplementation(id => new Promise(resolve => {
    finish = () => {
      stored.add(id)
      resolve({
        modelId: id,
        modelDir: '',
        bytes: 100,
      })
    }
  }))
  const preload = vi.fn()
  let current!: ReturnType<typeof useTtsModelRuntime>
  function Harness({ open }: { open: boolean }) {
    const runtime = useTtsModelRuntime({
      initialModelId: c.id,
      preload,
    })
    useLayoutEffect(() => {
      current = runtime
    })
    return open && <VoiceDownloads {...runtime.downloads} inUseModelIds={[]} />
  }
  const element = document.createElement('div')
  const root = createRoot(element)
  try {
    await act(async () => root.render(<Harness open={false} />))
    vi.mocked(api.getNativeTtsModelStatus).mockClear()
    await act(async () => root.render(<Harness open />))
    expect(vi.mocked(api.getNativeTtsModelStatus).mock.calls.flat()).toEqual([a.id, c.id])
    await act(async () => element.querySelector<HTMLButtonElement>('.manage-models-install')!.click())
    expect(current.modelId).toBe(c.id)
    await act(async () => root.render(<Harness open={false} />))
    await act(async () => emit({
      modelId: a.id,
      status: 'downloading',
      percent: 27,
      downloadedBytes: 27,
      totalBytes: 100,
      message: '',
    }))
    expect(api.getNativeTtsModelStatus).toHaveBeenCalledTimes(2)
    await act(async () => root.render(<Harness open />))
    expect(element.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('27')
    await act(async () => finish())
    await act(async () => current.setModelId(b.id))
    expect(current.modelId).toBe(b.id)
    expect(current.downloads.busyId).toBe('')
    expect(element.querySelector('progress')).toBeNull()
  } finally {
    await act(async () => root.unmount())
  }
})
