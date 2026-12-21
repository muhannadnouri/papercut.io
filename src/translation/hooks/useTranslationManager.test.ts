// @vitest-environment jsdom
import { act, createElement, Fragment, useEffect, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TranslationError, type TranslationStartRequest, type TranslationJobProgress, type TranslationModelInstallProgress, type TranslationModelInfo, type TranslationModelStatus } from '../api/nativeTranslation'
import { useTranslationManager } from './useTranslationManager'
import { ManageModelsDialog } from '../../components/ManageModelsDialog'
import { TranslationPanel } from '../components/TranslationPanel'

vi.mock('react-i18next', async original => ({ ...await original<typeof import('react-i18next')>(), useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) }))

const mock = vi.hoisted(() => ({ reader: vi.fn(), checkpoints: vi.fn(), discard: vi.fn(), deleteDocument: vi.fn(), exportPair: vi.fn(), start: vi.fn(), cancel: vi.fn(), list: vi.fn(), libraryChanged: vi.fn(), listen: vi.fn(), listenInstall: vi.fn(), installProgress: null as null | ((event: TranslationModelInstallProgress) => void), capabilities: vi.fn(), status: vi.fn(), install: vi.fn(), remove: vi.fn(), progress: null as null | ((event: TranslationJobProgress) => void) }))
vi.mock('../api/nativeTranslation', async importOriginal => ({
  ...await importOriginal<typeof import('../api/nativeTranslation')>(),
  listTranslationCheckpoints: mock.checkpoints,
  discardTranslationCheckpoint: mock.discard,
  deleteTranslatedDocument: mock.deleteDocument,
  exportTranslationPair: mock.exportPair,
  startTranslationJob: mock.start,
  cancelTranslationJob: mock.cancel,
  getTranslationCapabilities: mock.capabilities,
  getTranslationModelStatus: mock.status,
  installTranslationModel: mock.install,
  removeTranslationModel: mock.remove,
  listTranslatedDocuments: mock.list,
  getTranslatedDocumentInfo: mock.reader,
  listenTranslationProgress: mock.listen,
  listenTranslationModelInstallProgress: mock.listenInstall,
}))
let manager: ReturnType<typeof useTranslationManager>
let root: Root
let container: HTMLDivElement
let rejectJob: (error: unknown) => void
const request: TranslationStartRequest = { documentUrl: '/uploads/example.html', sourceLanguage: 'fr', targetLanguage: 'en', modelId: 'hy-mt3-7b-q4-k-m', qualityMode: 'balanced' }
const savedDocument = {
  id: 'saved-despite-lost-reply', title: 'Saved', documentUrl: '/uploads/translated.html',
  sourceDocumentUrl: request.documentUrl, sourceLanguage: 'fr', targetLanguage: 'en',
  modelId: request.modelId, status: 'stored', createdAtMs: 1, updatedAtMs: 1,
}
/** Keep the hook and real controls connected so disabled buttons cannot hide a broken retry. */
function Harness({ enabled = true, showPanel = true, readerUrl }: { enabled?: boolean; showPanel?: boolean; readerUrl?: string }) {
  const state = useTranslationManager({ enabled, readerUrl, onDocumentLibraryChanged: mock.libraryChanged })
  useEffect(() => { manager = state }, [state])
  const [modelsOpen, setModelsOpen] = useState(false)
  return createElement(Fragment, null, showPanel && createElement(TranslationPanel, {
    ...state,
    onOpenTranslatedDocument: () => {},
    onTranslateText: () => {},
    modelOperationBusy: Boolean(state.modelInstallState.installingModelId || state.modelRemoveState.removingModelId),
    onManageModels: () => setModelsOpen(true),
  }), modelsOpen && createElement(ManageModelsDialog, { translation: state, onClose: () => setModelsOpen(false) }))
}
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  mock.listenInstall.mockImplementation(handler => { mock.installProgress = handler; return Promise.resolve(() => {}) })
  mock.listen.mockImplementation(handler => { mock.progress = handler; return Promise.resolve(() => {}) })
  mock.capabilities.mockResolvedValue({ models: [] })
  mock.status.mockResolvedValue({ installed: false, installing: false })
  mock.cancel.mockResolvedValue(true)
  mock.checkpoints.mockResolvedValue([])
  mock.reader.mockResolvedValue(null)
  mock.list.mockResolvedValue([])
  mock.libraryChanged.mockResolvedValue(undefined)
  mock.start.mockImplementation(() => new Promise((_resolve, reject) => { rejectJob = reject }))
  container = document.createElement('div')
  root = createRoot(container)
  await act(async () => { root.render(createElement(Harness, {})) })
  vi.clearAllMocks()
})
afterEach(async () => {
  await act(async () => {
    rejectJob?.(new Error('Test cleanup'))
    await Promise.resolve()
    root.unmount()
  })
  container.remove()
  vi.unstubAllGlobals()
})
async function begin(modelId = request.modelId) {
  let running!: Promise<void>
  await act(async () => { running = manager.onStartTranslationPreflight({ ...request, modelId }, 'Synthetic book') })
  return { running }
}

it('reports an unresolved superseded strict translation refresh', async () => {
  let finishOlder!: () => void
  let finishNewer!: () => void
  mock.list.mockReturnValueOnce(new Promise(resolve => {
    finishOlder = () => resolve([])
  })).mockReturnValueOnce(new Promise(resolve => {
    finishNewer = () => resolve([])
  }))
  await act(async () => {
    const older = manager.refresh({ throwOnError: true })
    const rejected = expect(older).rejects.toThrow('superseded')
    const newer = manager.refresh()
    finishOlder()
    await rejected
    finishNewer()
    await newer
  })
})

describe('translation manager cancellation ownership', () => {
  it('keeps the current job when start and resume arrive together or during cancellation', async () => {
    let first!: Promise<void>
    const resume = () => manager.onStartTranslationPreflight({ ...request, resume: true }, 'Another book')
    await act(async () => {
      first = manager.onStartTranslationPreflight(request, 'First book')
      await resume()
    })
    await act(async () => { await manager.onCancelTranslation(); await resume() })
    expect(mock.start).toHaveBeenCalledTimes(1)
    expect(manager.startState.documentTitle).toBe('First book')
    await act(async () => { rejectJob(new TranslationError('operation-cancelled', 'Cancelled')); await first })
    const next = await begin()
    expect(mock.start).toHaveBeenCalledTimes(2)
    await act(async () => { rejectJob(new Error('Cleanup')); await next.running })
  })

  it('reopens an interrupted translation and resumes its saved settings under a fresh job ID', async () => {
    const prior = { ...request, jobId: 'interrupted', hardwareAcceleration: false, twoPassages: false }
    mock.checkpoints.mockResolvedValue([{ request: prior, title: 'Interrupted book', completed: 2, total: 6 }])
    mock.capabilities.mockResolvedValue({ available: true, models: [nativeModel] })
    mock.status.mockResolvedValue({ ...absent, installed: true })
    await act(async () => { root.render(createElement(Harness, { enabled: false })) })
    await act(async () => { root.render(createElement(Harness, { enabled: true })) })
    expect(container.textContent).toContain('Interrupted book')
    expect([...container.querySelectorAll('button')].some(b => b.textContent === 'translation.request.start')).toBe(false)
    const resume = [...container.querySelectorAll('button')].find(b => b.textContent === 'translation.recovery.resume')!
    await act(async () => { resume.click() })
    expect(mock.start).toHaveBeenCalledOnce()
    expect(mock.start.mock.calls[0][0]).toEqual({ ...prior, jobId: expect.any(String), resume: true })
    expect(manager.startState.jobId).not.toBe(prior.jobId)
    expect(container.textContent).not.toContain('translation.recovery.resume')
    expect(container.textContent).not.toContain('translation.recovery.discard')
  })

  it.each(['operation-cancelled', 'translation-failed'])('offers discard after %s and refreshes the checkpoint list', async code => {
    const { running } = await begin()
    const prior = { ...request, jobId: manager.startState.jobId }
    mock.checkpoints.mockResolvedValue([{ request: prior, title: 'Partial book', completed: 1, total: 4 }])
    await act(async () => { rejectJob(new TranslationError(code, 'Stopped')); await running })
    expect(container.textContent).toContain('Partial book')
    const discard = [...container.querySelectorAll('button')].find(b => b.textContent === 'translation.recovery.discard')!
    mock.checkpoints.mockResolvedValue([])
    await act(async () => { discard.click() })
    expect(mock.discard).toHaveBeenCalledExactlyOnceWith(prior)
    expect(container.textContent).not.toContain('Partial book')
    expect(mock.libraryChanged).not.toHaveBeenCalled()
  })

  it('reads saved coverage on a direct Library open without probing the model', async () => {
    mock.reader.mockResolvedValue({ ...savedDocument, retainedOriginals: 3, retryableOriginals: 0 })
    await act(async () => { root.render(createElement(Harness, { enabled: false, readerUrl: savedDocument.documentUrl })) })
    expect(manager.readerDraft?.retainedOriginals).toBe(3)
    expect(mock.list).not.toHaveBeenCalled()
    expect(mock.capabilities).not.toHaveBeenCalled()
    expect(mock.status).not.toHaveBeenCalled()
  })

  it('keeps the newer saved inventory when an older refresh finishes late', async () => {
    let finishOld!: (response: typeof savedDocument[]) => void
    mock.list.mockReturnValueOnce(new Promise(resolve => { finishOld = resolve }))
      .mockResolvedValueOnce([])
    await act(async () => { root.render(createElement(Harness, { enabled: false })) })
    await act(async () => { root.render(createElement(Harness, { enabled: true })) })
    mock.deleteDocument.mockResolvedValueOnce({ deleted: true })
    await act(async () => { await manager.onDeleteTranslatedDocument(savedDocument.id) })
    await act(async () => finishOld([savedDocument]))
    expect(manager.translatedDocuments).toEqual([])
  })

  it('keeps only the active job’s draft count and ignores late updates after cancellation', async () => {
    const progress = {
      jobId: 'other', status: 'translating', message: '', modelId: request.modelId,
      elapsedMs: 1, completedSegments: 1, totalSegments: 2, percent: 50,
    }
    const job = await begin()
    await act(async () => { mock.progress!({ ...progress, liveDraftBlocks: 3 }) })
    expect(manager.startState.progress).toBeNull()
    await act(async () => { root.render(createElement(Harness, { enabled: false })) })
    expect(manager.startState.checking).toBe(true)
    progress.jobId = manager.startState.jobId
    await act(async () => {
      mock.progress!({ ...progress, liveDraftBlocks: 3, preKeptFragments: 2, translatedPassages: 1, retainedOriginals: 2 })
      mock.progress!(progress)
    })
    expect(manager.startState.progress).toMatchObject({ liveDraftBlocks: 3, preKeptFragments: 2, translatedPassages: 1, retainedOriginals: 2 })
    await act(async () => {
      mock.progress!({ ...progress, status: 'cancelled' })
      mock.progress!({ ...progress, liveDraftBlocks: 7 })
    })
    expect(manager.startState.progress?.liveDraftBlocks).toBe(3)
    await act(async () => { rejectJob(new TranslationError('operation-cancelled', 'Cancelled')); await job.running })
    expect(manager.startState.terminalStatus).toBe('cancelled')
  })

  it('refreshes saved retry eligibility after an unchanged result without invalidating the Library', async () => {
    mock.list.mockResolvedValue([{ ...savedDocument, retryableOriginals: 0, retainedOriginals: 1 }])
    mock.start.mockImplementationOnce(async ({ jobId }) => ({ jobId, status: 'unchanged', message: 'Unchanged' }))
    await act(async () => {
      await manager.onStartTranslationPreflight({ ...request, retryVariantId: savedDocument.id }, 'Saved')
    })
    expect(manager.translatedDocuments[0].retryableOriginals).toBe(0)
    expect(mock.list).toHaveBeenCalledOnce()
    expect(mock.libraryChanged).not.toHaveBeenCalled()
  })

  it('cancels after admission if the first request arrived before the worker', async () => {
    mock.cancel.mockResolvedValueOnce(false)
    const native = await begin()
    const { jobId } = mock.start.mock.calls[0][0]
    await act(async () => { await manager.onCancelTranslation() })
    expect(mock.cancel).toHaveBeenCalledTimes(1)
    await act(async () => mock.progress!({
      jobId, status: 'loading-model', modelId: request.modelId, message: '',
      elapsedMs: 0, completedSegments: 0, totalSegments: 0, percent: 0,
    }))
    expect(mock.cancel.mock.calls).toEqual([[jobId], [jobId]])
    await act(async () => { rejectJob(new TranslationError('operation-cancelled', 'Translation cancelled')); await native.running })
  })

  it('keeps native engine cancellation on the existing Rust command', async () => {
    const native = await begin()
    expect(manager.startState.documentTitle).toBe('Synthetic book')
    expect(mock.start.mock.calls[0][1]).toBeUndefined()
    await act(async () => { await manager.onCancelTranslation() })
    expect(mock.cancel).toHaveBeenCalledExactlyOnceWith(mock.start.mock.calls[0][0].jobId)
    await act(async () => { rejectJob(new TranslationError('operation-cancelled', 'Translation cancelled')); await native.running })
    expect(manager.startState).toMatchObject({ checking: false, terminalStatus: 'cancelled' })
  })

})

const nativeModel: TranslationModelInfo = {
  id: 'hy-mt3-7b-q4-k-m', name: 'Hy-MT3', engine: 'llama.cpp', available: true,
  tier: 'fast', manifestState: 'pinned-file-manifest', sourceLanguages: ['fr'], targetLanguages: ['en'],
  defaultQualityMode: 'balanced', recommendedPlatforms: ['desktop'], licenseNotes: '', sizeNotes: '', notes: '',
}
const absent: TranslationModelStatus = {
  modelId: nativeModel.id, installed: false, installing: false, sourceUrl: '', sourceLabel: '',
  archiveBytes: 123, installedBytes: 0, sha256: '', message: '',
}

// Drive the model controls with a desktop catalog entry and a real event subscription.
async function workbench(openModels = false) {
  mock.capabilities.mockResolvedValue({
    available: true, backend: 'llama.cpp', platform: 'linux', reason: '', defaultQualityMode: 'balanced', models: [nativeModel],
  })
  mock.status.mockResolvedValue(absent)
  await act(async () => { await manager.refresh() })
  if (openModels) {
    await act(async () => { [...container.querySelectorAll('button')].find(b => b.textContent?.includes('translation.models.setup'))!.click() })
    await act(async () => { [...container.querySelectorAll('button')].find(b => b.textContent === 'common.manageModels')!.click() })
  }
}
function installButton() {
  return container.querySelector<HTMLButtonElement>('.manage-models-row .manage-models-install')!
}
function installProgress(modelId: string, status = 'downloading'): TranslationModelInstallProgress {
  return { modelId, status, message: 'Synthetic download progress', downloadedBytes: 30, totalBytes: 123, percent: 24 }
}

/** Drive real event ordering and buttons, rather than invoking a disabled retry handler directly. */
describe('download failure recovery through the workbench', () => {
  it.each([nativeModel.id])('retries %s after progress and failure, ignoring finished-attempt events', async modelId => {
    await workbench(true)
    let fail!: (reason: Error) => void
    mock.install.mockImplementationOnce(() => new Promise((_resolve, reject) => { fail = reject }))
    await act(async () => { installButton().click() })
    await act(async () => { mock.installProgress!(installProgress(modelId, 'starting')); mock.installProgress!(installProgress(modelId)) })
    expect(manager.modelStatuses[modelId].installing).toBe(true)
    expect(installButton().disabled).toBe(true)
    await act(async () => { fail(new Error('Download interrupted')) })
    expect(manager.showModelInstalledNotice).toBe(false)
    expect(manager.modelInstallState).toMatchObject({ installingModelId: '', progress: null, result: null, message: 'Download interrupted' })
    expect(manager.modelStatuses[modelId]).toMatchObject({ installed: false, installing: false })
    expect(installButton().disabled).toBe(false)
    // A queued event from the failed attempt cannot relock the retry control.
    await act(async () => { mock.installProgress!(installProgress(modelId)) })
    expect(installButton().disabled).toBe(false)
    expect(manager.modelInstallState.message).toBe('Download interrupted')
    let succeed!: (value: { modelId: string; bytes: number }) => void
    mock.install.mockImplementationOnce(() => new Promise(resolve => { succeed = resolve }))
    await act(async () => { installButton().click() })
    await act(async () => { mock.installProgress!({ ...installProgress(modelId), percent: 54, downloadedBytes: 66 }) })
    expect(manager.modelInstallState.progress?.percent).toBe(54)
    expect(installButton().disabled).toBe(true)
    mock.status.mockImplementation(async id => ({ ...absent, modelId: id, installed: true }))
    await act(async () => { succeed({ modelId, bytes: 123 }) })
    expect(mock.install).toHaveBeenCalledTimes(2)
    expect(manager.modelStatuses[modelId]).toMatchObject({ installed: true, installing: false })
    expect(manager.modelInstallState.result).toMatchObject({ modelId })
    expect(manager.showModelInstalledNotice).toBe(true)
    await act(async () => { manager.dismissModelInstalledNotice() })
    expect(manager.showModelInstalledNotice).toBe(false)
  })

  it('expires the install notice once, even across tab changes and a delayed command reply', async () => {
    vi.useFakeTimers()
    try {
      let finish!: (value: { modelId: string; bytes: number }) => void
      mock.install.mockImplementationOnce(() => new Promise(resolve => { finish = resolve }))
      const modelId = nativeModel.id
      let installing!: Promise<void>
      await act(async () => { installing = manager.onInstallTranslationModel(modelId) })
      await act(async () => { mock.installProgress!(installProgress(modelId, 'installed')) })
      expect(manager.showModelInstalledNotice).toBe(true)
      await act(async () => { root.render(createElement(Harness, { enabled: false })) })
      await act(async () => { vi.advanceTimersByTime(6000) })
      expect(manager.showModelInstalledNotice).toBe(false)
      await act(async () => { finish({ modelId, bytes: 123 }); await installing })
      await act(async () => { root.render(createElement(Harness, { enabled: true })) })
      expect(manager.showModelInstalledNotice).toBe(false)
    } finally {
      vi.useRealTimers()
    }
  })

  it('releases retry but never advertises verified assets if the failure status check also fails', async () => {
    await workbench(true)
    let fail!: (reason: Error) => void
    mock.install.mockImplementationOnce(() => new Promise((_resolve, reject) => { fail = reject }))
    await act(async () => { installButton().click(); mock.installProgress!(installProgress(nativeModel.id)) })
    mock.status.mockRejectedValueOnce(new Error('Status unavailable'))
    await act(async () => { fail(new Error('Download interrupted')) })
    expect(installButton().disabled).toBe(false)
    expect(manager.modelInstallState.message).toBe('Download interrupted')
    expect(manager.modelStatuses[nativeModel.id]).toMatchObject({ installed: false, installing: false })
    expect(manager.modelStatuses[nativeModel.id].installed).toBe(false)
  })

  it('still observes a native install already running when the workbench refreshes', async () => {
    await workbench(true)
    mock.status.mockResolvedValueOnce({ ...absent, installing: true })
    await act(async () => { await manager.refresh() })
    await act(async () => { mock.installProgress!(installProgress(nativeModel.id)) })
    expect(manager.modelInstallState.installingModelId).toBe(nativeModel.id)
    await act(async () => { mock.installProgress!(installProgress(nativeModel.id, 'installed')) })
    expect(manager.modelStatuses[nativeModel.id]).toMatchObject({ installed: true, installing: false })
    await act(async () => { mock.installProgress!(installProgress(nativeModel.id)) })
    expect(manager.modelStatuses[nativeModel.id]).toMatchObject({ installed: true, installing: false })
    expect(mock.install).not.toHaveBeenCalled()
  })

  it('keeps a restored valid pack verified after an unsuccessful repair', async () => {
    await workbench(true)
    mock.install.mockRejectedValueOnce(new Error('Repair interrupted'))
    mock.status.mockResolvedValueOnce({ ...absent, installed: true, installedBytes: 123 })
    await act(async () => { installButton().click() })
    expect(manager.modelStatuses[nativeModel.id]).toMatchObject({ installed: true, installing: false })
    expect(manager.modelInstallState.message).toBe('Repair interrupted')
  })
})

describe('command rejection finalizes visible progress', () => {
  it.each([
    ['loading-model', 'translation-failed', 'failed', 'translation.status.translationFailed'],
    ['loading-model', 'operation-cancelled', 'cancelled', 'translation.progress.status.cancelled'],
  ])('%s ends as %s without a native terminal event', async (phase, code, status, label) => {
    await workbench()
    const { running } = await begin(nativeModel.id)
    const jobId = manager.startState.jobId
    const progress = { jobId, status: phase, message: 'Loading', totalSegments: 0, completedSegments: 0, percent: 0, elapsedMs: 10 } as TranslationJobProgress
    await act(async () => { mock.progress!(progress) })
    expect(container.querySelector('.translation-job-progress .spinner')).not.toBeNull()
    if (code === 'operation-cancelled') await act(async () => { await manager.onCancelTranslation() })
    await act(async () => { rejectJob(new TranslationError(code, 'Synthetic load ended')); await running })
    expect(manager.startState).toMatchObject({ checking: false, cancelling: false, result: null, progress: { ...progress, status } })
    expect(container.querySelector('.translation-job-progress .spinner')).toBeNull()
    expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext')).toBe(label)
    // A late native notification cannot restart the ended animation.
    await act(async () => { mock.progress!({ ...progress, message: 'Late loading' }) })
    expect(manager.startState.progress?.status).toBe(status)
    const retry = await begin(nativeModel.id)
    expect(manager.startState.jobId).not.toBe(jobId)
    expect(manager.startState.progress).toBeNull()
    await act(async () => { rejectJob(new TranslationError('operation-cancelled', 'Cleanup')); await retry.running })
  })

  it('retains partial counts and the actionable error after a rejection', async () => {
    await workbench()
    const { running } = await begin(nativeModel.id)
    const progress = { jobId: manager.startState.jobId, status: 'translating', message: 'Translating', totalSegments: 10, completedSegments: 4, percent: 40, elapsedMs: 10 } as TranslationJobProgress
    await act(async () => { mock.progress!(progress) })
    await act(async () => { rejectJob(new TranslationError('quality-check-failed', 'Synthetic quality failure')); await running })
    expect(manager.startState.progress).toMatchObject({ ...progress, status: 'failed' })
    expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('40')
    expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext')).toBe('translation.status.translationFailed')
    expect(manager.startState.message).not.toBe('Synthetic quality failure')
    expect(manager.startState.message).not.toBe('Translating')
  })
})

describe('saved translation action notices', () => {
  it('reports failed deletion and keeps the saved document available', async () => {
    mock.list.mockResolvedValue([savedDocument])
    await workbench()
    mock.deleteDocument.mockResolvedValueOnce({ id: savedDocument.id, deleted: false, bytesFreed: 0, message: 'Storage is busy' })
    await act(async () => manager.onDeleteTranslatedDocument(savedDocument.id))
    expect(manager.actionNotice).toEqual({ status: 'error', message: 'Storage is busy' })
    expect(manager.translatedDocuments).toEqual([savedDocument])
    expect(mock.libraryChanged).toHaveBeenCalledExactlyOnceWith(undefined)
  })

  it('invalidates search for a confirmed draft deletion', async () => {
    mock.list.mockResolvedValue([savedDocument])
    await workbench()
    mock.deleteDocument.mockResolvedValueOnce({
      id: savedDocument.id,
      deleted: true,
      bytesFreed: 12,
      message: 'Deleted',
    })
    mock.list.mockResolvedValue([])
    await act(async () => manager.onDeleteTranslatedDocument(savedDocument.id))
    expect(manager.translatedDocuments).toEqual([])
    expect(mock.libraryChanged).toHaveBeenCalledExactlyOnceWith(savedDocument.documentUrl)
  })

  it('reports export failure and clears the notice when a later export is cancelled', async () => {
    mock.exportPair.mockRejectedValueOnce(new Error('Source unavailable')).mockResolvedValueOnce(false)
    await act(async () => manager.onExportTranslatedDocument(savedDocument))
    expect(manager.actionNotice?.status).toBe('error')
    expect(manager.exportingDocumentId).toBe('')
    await act(async () => manager.onExportTranslatedDocument(savedDocument))
    expect(manager.actionNotice).toBeNull()
    expect(mock.exportPair).toHaveBeenNthCalledWith(2, savedDocument.id)
  })
})

describe('saved command results seal terminal progress', () => {
  it('keeps a dismissed completion hidden after leaving and returning to Translate', async () => {
    await workbench()
    mock.list.mockResolvedValue([savedDocument])
    mock.start.mockImplementation(async ({ jobId }: TranslationStartRequest) => ({ jobId, status: 'stored', message: 'Saved' }))
    const start = async () => { await act(async () => manager.onStartTranslationPreflight(request, 'Synthetic book')) }
    const dismiss = '[aria-label="translation.status.dismissTranslation"]'
    await start()
    await act(async () => container.querySelector<HTMLButtonElement>(dismiss)!.click())
    expect(container.querySelector('.translation-job-card')).toBeNull()
    expect(manager.startState.result?.status).toBe('stored')

    await act(async () => root.render(createElement(Harness, { enabled: false, showPanel: false })))
    await act(async () => root.render(createElement(Harness, {})))
    expect(container.querySelector('.translation-job-card')).toBeNull()
    expect(container.querySelector('.translation-document-item')?.textContent).toContain(savedDocument.title)

    await start()
    expect(container.querySelector(dismiss)).not.toBeNull()
  })

  it('retains the saved result after refresh and late progress events', async () => {
    const status = 'stored'
    await workbench()
    let finish!: (value: { jobId: string; status: string; message: string }) => void
    mock.start.mockImplementationOnce(() => new Promise(resolve => { finish = resolve }))
    const { running } = await begin(nativeModel.id)
    const jobId = manager.startState.jobId
    const progress = { jobId, status: 'storing', message: 'Saving', totalSegments: 10, completedSegments: 8, percent: 80, elapsedMs: 10 } as TranslationJobProgress
    await act(async () => { mock.progress!(progress) })
    await act(async () => {
      mock.progress!({ ...progress, status, message: 'Saved', completedSegments: 10, percent: 100 })
      mock.progress!({ ...progress, message: 'Late saving event' })
    })
    expect(manager.startState).toMatchObject({ checking: true, progress: { status, percent: 100 }, message: 'Saved' })
    mock.list.mockResolvedValue([{ ...savedDocument, modelId: nativeModel.id, status }])
    await act(async () => { finish({ jobId, status, message: 'Saved' }); await running })
    expect(manager.startState).toMatchObject({ checking: false, cancelling: false, result: { status }, progress: { status, percent: 100, completedSegments: 10 } })
    expect(manager.translatedDocuments[0].status).toBe(status)
    expect(mock.libraryChanged).toHaveBeenCalledOnce()
    await act(async () => { mock.progress!({ ...progress, message: 'Late saving event' }) })
    expect(manager.startState.progress?.status).toBe(status)
    expect(manager.startState.message).toBe('Saved')
    expect(container.querySelector('[role="progressbar"]')).toBeNull()
    expect(container.textContent).toContain('translation.status.translationComplete')
  })
})
