// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { exportTranslationPair, getLiveDraftPage, getTranslationCapabilities, getTranslationHardware, HY_MT3_MODEL_ID, resetTranslationCapabilities, startTranslationJob } from './nativeTranslation'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

beforeEach(() => {
  vi.stubGlobal('window', { __TAURI_INTERNALS__: {} })
  invoke.mockReset()
  resetTranslationCapabilities()
})
afterEach(() => vi.unstubAllGlobals())

it('offers only Hy-MT3 from desktop catalogs, including older native catalogs', async () => {
  const hy = { id: HY_MT3_MODEL_ID, available: true }
  const small = { id: 'hy-mt3-1.8b-q4-k-m', available: true }
  const q8 = { id: 'hy-mt3-7b-q8-0', available: true }
  invoke.mockResolvedValue({ platform: 'linux', available: true, models: [{ id: 'old-model', available: true }, hy, small, q8] })
  await expect(getTranslationCapabilities()).resolves.toMatchObject({ available: true, models: [hy, small, q8] })
  await getTranslationCapabilities()
  expect(invoke).toHaveBeenCalledExactlyOnceWith('translation_capabilities', undefined)
})

it.each(['ios', 'android'])('accepts both models when translation is compiled on %s', async platform => {
  const models = [HY_MT3_MODEL_ID, 'hy-mt3-1.8b-q4-k-m'].map(id => ({ id, available: true }))
  invoke.mockResolvedValue({ platform, available: true, models })
  await expect(getTranslationCapabilities()).resolves.toMatchObject({ available: true, models })
})

it.each(['ios', 'android'])('reports the unavailable backend on %s builds compiled without translation', async platform => {
  invoke.mockResolvedValue({ platform, available: false, models: [] })
  await expect(getTranslationCapabilities()).resolves.toMatchObject({ available: false, models: [] })
})

it('requests the native translation hardware without starting a job', async () => {
  const hardware = { gpuName: 'Intel Arc Graphics', supportsTwoPassages: true }
  invoke.mockResolvedValue(hardware)
  await expect(getTranslationHardware()).resolves.toEqual(hardware)
  expect(invoke).toHaveBeenCalledExactlyOnceWith('get_translation_hardware', undefined)
})

it('dispatches the document and language pair to the native runner', async () => {
  const request = { modelId: HY_MT3_MODEL_ID, documentUrl: 'book.html', sourceLanguage: 'es', targetLanguage: 'en', qualityMode: 'balanced', hardwareAcceleration: true, twoPassages: true }
  invoke.mockResolvedValue({ jobId: 'a', status: 'stored' })
  await expect(startTranslationJob(request)).resolves.toMatchObject({ status: 'stored' })
  expect(invoke).toHaveBeenCalledExactlyOnceWith('translation_start', { request })
})

it('passes the saved variant ID to the native ZIP picker and preserves cancellation', async () => {
  invoke.mockResolvedValue(false)
  await expect(exportTranslationPair('saved-two')).resolves.toBe(false)
  expect(invoke).toHaveBeenCalledExactlyOnceWith('translation_export_pair', { id: 'saved-two' })
})

it('addresses a bounded live range within one translation job', async () => {
  const page = { blocks: [], total: 0 }
  invoke.mockResolvedValue(page)
  await expect(getLiveDraftPage('job-id', 32, 16)).resolves.toEqual(page)
  expect(invoke).toHaveBeenCalledExactlyOnceWith('translation_live_draft_page', {
    jobId: 'job-id', offset: 32, limit: 16,
  })
})
