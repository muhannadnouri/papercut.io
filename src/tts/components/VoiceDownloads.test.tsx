// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { FALLBACK_TTS_MODELS } from '../models'
import type { NativeTtsModelStatus } from '../api/nativeTts'
import { VoiceDownloads } from './VoiceDownloads'

vi.mock('react-i18next', async (importOriginal) => ({
  ...await importOriginal<typeof import('react-i18next')>(),
  useTranslation: () => ({
    t: (key: string) => key,
    i18n: { language: 'en' },
  }),
}))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

it('protects shared files used by another language and confirms removal for the whole pack', async () => {
  const [model, alias] = FALLBACK_TTS_MODELS
  const changeFiles = vi.fn()
  const props = {
    packs: [[model, alias]],
    available: true,
    unavailableReason: '',
    statuses: {
      [model.id]: {
        installed: true,
        hasStoredFiles: true,
        installedBytes: 1024,
      } as NativeTtsModelStatus,
    },
    errors: {},
    modelProgress: null,
    busyId: '',
    refreshCatalog: vi.fn(),
    changeFiles,
  }
  const element = document.createElement('div')
  const root = createRoot(element)
  const remove = () => element.querySelector<HTMLButtonElement>('.manage-models-remove')!
  try {
    await act(async () => root.render(<VoiceDownloads {...props} inUseModelIds={[alias.id]} />))
    const installed = element.querySelector('.manage-models-heading .model-setup-state-installed')
    expect(installed?.textContent).toBe('tts.setup.installed')
    expect(installed?.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
    expect(remove().disabled).toBe(true)
    await act(async () => root.render(<VoiceDownloads {...props} inUseModelIds={[]} />))
    await act(async () => remove().click())
    expect(changeFiles).not.toHaveBeenCalled()
    await act(async () => element.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(changeFiles).toHaveBeenCalledExactlyOnceWith(model.id, 'remove')
  } finally {
    await act(async () => root.unmount())
  }
})

it('shows the selected alias first, preserves the shared pack action and discloses other packs', async () => {
  const [model, alias] = FALLBACK_TTS_MODELS
  const silma = FALLBACK_TTS_MODELS.find(item => item.family === 'silma-f5')!
  const missing = {
    installSupported: true,
    runtimeInstalled: false,
  } as NativeTtsModelStatus
  const changeFiles = vi.fn()
  const props = {
    packs: [[silma], [model, alias]],
    available: true,
    unavailableReason: '',
    statuses: {
      [model.id]: missing,
      [silma.id]: missing,
    },
    errors: {},
    modelProgress: null,
    busyId: '',
    inUseModelIds: [],
    refreshCatalog: vi.fn(),
    changeFiles,
  }
  const element = document.createElement('div')
  const root = createRoot(element)
  try {
    await act(async () => root.render(<VoiceDownloads {...props} contextModelId={alias.id} />))
    expect(element.querySelector('strong')?.textContent).toBe(alias.name)
    const details = element.querySelector('details')!
    expect(details.open).toBe(false)
    expect(details.querySelector('strong')?.textContent).toBe(silma.name)
    const download = element.querySelector<HTMLButtonElement>('.manage-models-install')!
    expect(download.firstElementChild?.tagName).toBe('svg')
    await act(async () => download.click())
    expect(changeFiles).toHaveBeenCalledExactlyOnceWith(alias.id, 'install')
    await act(async () => root.render(<VoiceDownloads {...props} contextModelId={model.id} busyId={alias.id}
      modelProgress={{
        modelId: alias.id,
        status: 'downloading',
        percent: 30,
        downloadedBytes: 30,
        totalBytes: 100,
        message: '',
      }} />))
    expect(element.querySelector('strong')?.textContent).toBe(model.name + ' · tts.setup.recommended')
    expect(element.querySelector('.manage-models-row .manage-models-actions')?.children).toHaveLength(0)
    expect(element.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('30')
    await act(async () => root.render(<VoiceDownloads {...props} />))
    expect(element.querySelector('details')).toBeNull()
    expect(element.querySelector('strong')?.textContent).toBe(silma.name)
    expect(element.querySelector('.manage-models-install')?.textContent).toBe('common.download')
    expect(element.textContent).toContain('tts.setup.installRuntimeNote')
  } finally {
    await act(async () => root.unmount())
  }
})
