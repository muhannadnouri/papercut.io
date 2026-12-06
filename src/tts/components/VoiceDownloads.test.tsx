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
