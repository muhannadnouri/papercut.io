// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TranslationPanel } from './TranslationPanel'
import type { TranslatedDocumentInfo, TranslationModelInfo, TranslationModelStatus } from '../api/nativeTranslation'

const getPage = vi.hoisted(() => vi.fn())
const exportPair = vi.hoisted(() => vi.fn())
const probeHardware = vi.hoisted(() => vi.fn())
vi.mock('../api/nativeTranslation', async original => ({
  ...await original<typeof import('../api/nativeTranslation')>(),
  getTranslationHardware: probeHardware,
  getLiveDraftPage: getPage,
  exportTranslationPair: exportPair,
}))

// Interpolate confirmation payloads so refresh tests can detect a stale document title.
vi.mock('react-i18next', async original => ({
  ...await original<typeof import('react-i18next')>(),
  useTranslation: () => ({
    t: (key: string, options?: { count?: number; language?: string; size?: string; title?: string; device?: string; downloaded?: string; total?: string; translated?: number; retained?: number }) => {
      if (key === 'translation.documents.partialDraft') return `Partial draft · ${options?.count} in ${options?.language}`
      if (key === 'translation.progress.extraFragments') return options?.count + ' additional fragments'
      if (key === 'translation.progress.coverage') return `${options?.translated} translated, ${options?.retained} kept`
      if (key === 'translation.hardware.onePassageSummary') return options?.device + ' · 1 passage at a time'
      if (key === 'translation.hardware.twoPassageSummary') return options?.device + ' · Up to 2 passages at a time'
      if (key === 'translation.progress.downloadSize') return options?.downloaded + ' of ' + options?.total
      if (key === 'translation.progress.retainedPassage') return 'Kept in the original language (' + options?.language + ')'
      if (key === 'translation.progress.device') return 'Using ' + options?.device
      if (key === 'translation.confirmModelRemove.description') return `${key} ${options?.size ?? ''}`
      if (key === 'translation.confirmDelete.description') return `${key} ${options?.title ?? ''}`
      return key
    },
    i18n: { language: 'en' },
  }),
}))
vi.mock('../../i18n', () => ({ default: { t: (key: string) => key }, currentAppLocale: () => 'en' }))
const hy: TranslationModelInfo = {
  id: 'hy-mt3-7b-q4-k-m', name: 'Hy-MT3', engine: 'llama.cpp', available: true,
  tier: 'quality', manifestState: 'pinned-file-manifest', sourceLanguages: ['fr', 'es'], targetLanguages: ['en'],
  defaultQualityMode: 'balanced', recommendedPlatforms: ['desktop'], licenseNotes: '', sizeNotes: '', notes: '',
}
const installed: TranslationModelStatus = { modelId: hy.id, installed: true, installing: false, sourceUrl: '', sourceLabel: '', archiveBytes: 42, installedBytes: 42, sha256: '', message: '' }
let root: Root
let container: HTMLDivElement
let props: ComponentProps<typeof TranslationPanel>

/** Render the real picker and action handlers; no browser-layout or model-inference claim. */
async function render(overrides: Partial<typeof props> = {}) {
  props = { ...props, ...overrides }
  await act(async () => { root.render(<TranslationPanel {...props} />) })
}
function button(text: string) {
  const found = [...container.querySelectorAll('button')].find(b => b.textContent?.includes(text))
  if (!found) throw new Error(`Missing button ${text}`)
  return found
}
async function click(text: string) { await act(async () => { button(text).click() }) }
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  getPage.mockReset()
  exportPair.mockReset()
  probeHardware.mockReset().mockResolvedValue({ gpuName: 'Intel Arc', supportsTwoPassages: true })
  container = document.createElement('div'); document.body.append(container); root = createRoot(container)
  props = {
    capabilities: { available: true, backend: 'test', reason: '', platform: 'linux', defaultQualityMode: 'balanced', models: [hy] },
    checkpoints: [], onDiscardCheckpoint: vi.fn(), deleteState: null, error: '', loading: false, modelInstallState: { installingModelId: '', progress: null, result: null, message: '' },
    modelRemoveState: { removingModelId: '', result: null, message: '' }, modelStatuses: {},
    selectedDocument: { title: 'Book', url: '/uploads/book.html', format: 'html' },
    startState: { checking: false, cancelling: false, jobId: '', progress: null, result: null, message: '' }, translatedDocuments: [],
    onCancelTranslation: vi.fn(), onDeleteTranslatedDocument: vi.fn(), onOpenTranslatedDocument: vi.fn(),
    onInstallTranslationModel: vi.fn(), onRemoveTranslationModel: vi.fn(), onStartTranslationPreflight: vi.fn(), refresh: vi.fn(),
  }
  await render()
})
afterEach(async () => { await act(async () => root.unmount()); container.remove(); vi.unstubAllGlobals() })

describe('Hy-MT3 desktop workbench', () => {
  it('uses the sole installed size and dispatches the chosen model when both are installed', async () => {
    const small = { ...hy, id: 'hy-mt3-1.8b-q4-k-m', name: 'Hy-MT3 1.8B', tier: 'compact' }
    const statuses = { [small.id]: { ...installed, modelId: small.id } }
    await render({ capabilities: { ...props.capabilities!, models: [hy, small] }, modelStatuses: statuses })
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({ modelId: small.id }), 'Book')
    await render({ modelStatuses: { ...statuses, [hy.id]: installed } })
    expect(container.querySelector('select:has(option[value="hy-mt3-1.8b-q4-k-m"])')).toBeNull()
    await render({ selectedDocument: null })
    await click('translation.models.setup')
    const picker = container.querySelector<HTMLSelectElement>('[role="dialog"] select:has(option[value="hy-mt3-1.8b-q4-k-m"])')!
    expect(picker.value).toBe(hy.id)
    expect(container.querySelector('.app-dialog-header p')?.textContent).toBe(hy.name)
    await act(async () => { picker.value = small.id; picker.dispatchEvent(new Event('change', { bubbles: true })) })
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-close')!.click())
    expect(localStorage.getItem('papercut.translationModel')).toBe(small.id)
    expect(button('translation.models.setup').textContent).toContain(small.name)
    await render({ selectedDocument: { title: 'Book', url: '/uploads/book.html', format: 'html' } })
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({ modelId: small.id }), 'Book')
  })

  it('shows the effective device and limit and remembers advanced settings across remounts', async () => {
    expect(container.textContent).toContain('Intel Arc (GPU) · 1 passage at a time')
    await click('translation.models.setup')
    const dialog = container.querySelector('[role="dialog"]')!
    expect(dialog.textContent).toContain('Intel Arc (GPU) · 1 passage at a time')
    const details = dialog.querySelector('details')!
    expect(details.open).toBe(false)
    details.querySelector('summary')!.click()
    const [acceleration, parallel] = details.querySelectorAll<HTMLInputElement>('input')
    expect(details.querySelector('#' + parallel.getAttribute('aria-describedby'))?.textContent)
      .toBe('translation.hardware.memoryFallback')
    expect(acceleration.checked).toBe(true)
    expect(parallel.checked).toBe(false)
    await act(async () => parallel.click())
    expect(dialog.textContent).toContain('Intel Arc (GPU) · Up to 2 passages at a time')
    await act(async () => acceleration.click())
    expect(parallel.disabled).toBe(true)
    expect(dialog.textContent).toContain('CPU · 1 passage at a time')
    await act(async () => root.unmount())
    root = createRoot(container)
    await render({ modelStatuses: { [hy.id]: installed } })
    expect(container.textContent).toContain('CPU · 1 passage at a time')
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledWith(expect.objectContaining({
      hardwareAcceleration: false, twoPassages: false,
    }), 'Book')
    await click('translation.models.setup')
    const reopened = container.querySelector('[role="dialog"]')!
    reopened.querySelector('summary')!.click()
    await act(async () => reopened.querySelector<HTMLInputElement>('input')!.click())
    expect(reopened.textContent).toContain('Intel Arc (GPU) · Up to 2 passages at a time')
    await act(async () => reopened.querySelector<HTMLButtonElement>('.app-dialog-close')!.click())
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({
      hardwareAcceleration: true, twoPassages: true,
    }), 'Book')
  })

  it('announces a pending probe and falls back to one CPU passage if detection fails', async () => {
    await act(async () => root.unmount())
    root = createRoot(container)
    let fail!: () => void
    probeHardware.mockImplementation(() => new Promise((_resolve, reject) => { fail = reject }))
    await render({ modelStatuses: { [hy.id]: installed } })
    expect(button('translation.workbench.run').disabled).toBe(true)
    expect(container.querySelector('.translation-hardware-summary[role="status"]')?.textContent)
      .toBe('translation.hardware.checking')
    await act(async () => fail())
    expect(container.textContent).toContain('CPU · 1 passage at a time')
    expect(container.textContent).toContain('translation.hardware.probeFailed')
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledWith(expect.objectContaining({
      hardwareAcceleration: false, twoPassages: false,
    }), 'Book')
  })

  it('shows one CPU passage and disables acceleration when no GPU is available', async () => {
    await act(async () => root.unmount())
    root = createRoot(container)
    probeHardware.mockResolvedValue({ gpuName: null, supportsTwoPassages: false })
    await render()
    await click('translation.models.setup')
    const dialog = container.querySelector('[role="dialog"]')!
    expect(dialog.textContent).toContain('CPU · 1 passage at a time')
    const [acceleration, parallel] = dialog.querySelectorAll<HTMLInputElement>('input')
    expect(acceleration.disabled).toBe(true)
    expect(acceleration.checked).toBe(false)
    expect(dialog.querySelector('#' + acceleration.getAttribute('aria-describedby'))?.textContent)
      .toBe('translation.hardware.noGpu')
    expect(parallel.disabled).toBe(true)
  })

  it('honors GPU acceleration on hardware limited to one passage', async () => {
    await act(async () => root.unmount())
    root = createRoot(container)
    localStorage.setItem('papercut.translationPreferences.v1', JSON.stringify({
      hardwareAcceleration: true, twoPassages: true,
    }))
    probeHardware.mockResolvedValue({ gpuName: 'Discrete GPU', supportsTwoPassages: false })
    await render({ modelStatuses: { [hy.id]: installed } })
    expect(container.textContent).toContain('Discrete GPU (GPU) · 1 passage at a time')
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledWith(expect.objectContaining({
      hardwareAcceleration: true, twoPassages: false,
    }), 'Book')
  })

  it('shows automatic recovery with the document progress and cancel control', async () => {
    await render({ startState: { ...props.startState, checking: true, jobId: 'hy', message: 'recovering', progress: {
      jobId: 'hy', modelId: hy.id, status: 'recovering', message: 'recovering',
      elapsedMs: 1, completedSegments: 1, totalSegments: 4, percent: 25,
    } } })
    expect(container.textContent).toContain('translation.progress.status.recovering')
    expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('25')
    expect(button('common.cancel').disabled).toBe(false)
  })

  it.each(['Intel Graphics (Vulkan GPU)', 'Core Ultra (CPU)'])('shows the device reported by the running job: %s', async device => {
    await render({ startState: { ...props.startState, checking: true, jobId: 'hy', message: 'translating', progress: {
      jobId: 'hy', modelId: 'hy-mt3-7b-q4-k-m', status: 'translating', device, message: '', percent: 0,
      elapsedMs: 1, completedSegments: 0, totalSegments: 1,
    } } })
    expect(container.textContent).toContain('Using ' + device)
  })

  const runningProgress = {
    jobId: 'hy', modelId: hy.id, status: 'translating', message: '', percent: 50,
    elapsedMs: 1, completedSegments: 1, totalSegments: 2, liveDraftBlocks: 1,
  }
  function draftBlock(index: number) {
    return {
      sectionOrdinal: index, language: index === 1 ? 'fr' : 'en', retained: index === 1,
      retentionReason: index === 1 ? 'protected-destination' : undefined, formattingReview: index === 0,
      headingLevel: index === 0 ? 2 : undefined, readerPassagePath: `p:nth-of-type(${index + 1})`,
      runs: [{ text: 'Full passage ' + index + ' <script>', bold: true, italic: true, small: true,
        superscript: true, code: true, href: 'javascript:throw 1' }],
    }
  }
  it('fetches complete pages only when opened, appends in place, and continues at the visible passage', async () => {
    getPage.mockResolvedValueOnce({ total: 1, blocks: [draftBlock(0)] })
      .mockResolvedValueOnce({ total: 2, blocks: [draftBlock(1)] })
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true, progress: runningProgress } })
    expect(getPage).not.toHaveBeenCalled()
    const trigger = button('translation.progress.liveDraft')
    const actions = trigger.parentElement!
    expect(actions.contains(button('common.cancel'))).toBe(true)
    expect(actions.closest('.translation-alert')?.querySelector('[role="progressbar"]')).toBeTruthy()
    expect(container.querySelector('.translation-panel > .panel-toggle')?.textContent).not.toContain('translation.status.available')
    trigger.focus()
    await act(async () => trigger.click())
    expect(getPage).toHaveBeenCalledExactlyOnceWith('hy', 0, 32)
    const reader = container.querySelector<HTMLElement>('.translation-live-reader')!
    const activity = container.querySelector('.translation-live-activity')!
    expect(activity.textContent).toBe('translation.progress.status.translating')
    expect(activity.querySelector('.spinner')?.getAttribute('aria-hidden')).toBe('true')
    expect(reader.contains(activity)).toBe(false)
    const first = reader.firstElementChild!
    expect(first.querySelector('h2[lang="en"] sup small strong em code')?.textContent).toBe('Full passage 0 <script>')
    expect(first.textContent).toContain('translation.documents.formattingNeedsReview')
    expect(first.querySelector('a, script')).toBeNull()
    expect(reader.closest('[role="dialog"]')?.getAttribute('aria-modal')).toBe('true')
    reader.focus()
    reader.scrollTop = 75
    await render({ startState: { ...props.startState, progress: { ...runningProgress, liveDraftBlocks: 2 } } })
    expect(getPage).toHaveBeenLastCalledWith('hy', 1, 31)
    expect(reader.firstElementChild).toBe(first)
    expect(reader.scrollTop).toBe(75)
    expect(document.activeElement).toBe(reader)
    expect(reader.lastElementChild?.textContent).toContain('Kept in the original language (French)')
    expect(reader.lastElementChild?.textContent).toContain('translation.progress.retentionReasons.protected-destination')
    expect(button('common.cancel').disabled).toBe(false)
    await render({ startState: { ...props.startState, progress: { ...runningProgress, status: 'storing', liveDraftBlocks: 2 } } })
    expect(activity.textContent).toBe('translation.progress.status.storing')
    expect(reader.scrollTop).toBe(75)
    vi.spyOn(reader, 'getBoundingClientRect').mockReturnValue({ top: 0, bottom: 80 } as DOMRect)
    vi.spyOn(reader.children[1], 'getBoundingClientRect').mockReturnValue({ top: 0, bottom: 60 } as DOMRect)
    await render({ startState: { ...props.startState, checking: false, message: 'Saved',
      result: { jobId: 'hy', status: 'stored', message: 'Saved', documentUrl: '/uploads/saved.html' } } })
    expect(container.querySelector('.translation-live-activity')).toBeNull()
    expect(props.onOpenTranslatedDocument).toHaveBeenCalledExactlyOnceWith('/uploads/saved.html', { readerPassagePath: 'p:nth-of-type(2)' })
  })

  it('cancels the job inside the modal and ignores an in-flight page after cancellation', async () => {
    let finish!: (result: unknown) => void
    getPage.mockImplementationOnce(() => new Promise(resolve => { finish = resolve }))
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true,
      progress: { ...runningProgress, liveDraftBlocks: 75 } } })
    await click('translation.progress.liveDraft')
    await click('translation.progress.cancelTranslation')
    expect(props.onCancelTranslation).toHaveBeenCalledOnce()
    await render({ startState: { ...props.startState, checking: false, terminalStatus: 'cancelled', message: 'Cancelled' } })
    await act(async () => finish({ total: 75, blocks: [draftBlock(0)] }))
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(props.onOpenTranslatedDocument).not.toHaveBeenCalled()
  })

  it.each([true, false])('dismisses with Escape and restores trigger focus (reduced motion %s)', async reduced => {
    vi.stubGlobal('matchMedia', () => ({ matches: reduced }))
    getPage.mockResolvedValue({ total: 1, blocks: [draftBlock(0)] })
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true, progress: runningProgress } })
    const trigger = button('translation.progress.liveDraft')
    await click('translation.progress.liveDraft')
    await act(async () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })))
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(document.activeElement).toBe(trigger)
    await render({ startState: { ...props.startState, checking: false, message: 'Saved',
      result: { jobId: 'hy', status: 'stored', message: 'Saved', documentUrl: '/uploads/saved.html' } } })
    expect(props.onOpenTranslatedDocument).not.toHaveBeenCalled()
  })

  it('accounts separately for retained reader passages and source fragments', async () => {
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true, progress: {
      ...runningProgress, completedSegments: 31, totalSegments: 48, translatedPassages: 26,
      retainedOriginals: 20, preKeptFragments: 15,
    } } })
    expect(container.textContent).toContain('26 translated, 5 kept')
    expect(container.textContent).toContain('15 additional fragments')
  })

  it('distinguishes live passage counts from the coverage of the saved copy', async () => {
    const progress = {
      jobId: 'hy', modelId: hy.id, status: 'translating', message: '', percent: 50,
      elapsedMs: 1, completedSegments: 2, totalSegments: 4, translatedPassages: 2, retainedOriginals: 0,
    }
    await render({ startState: { ...props.startState, checking: true, jobId: 'hy', progress } })
    expect(container.querySelector('[role="status"]')?.textContent).toContain('2 translated, 0 kept')
    const result = { jobId: 'hy', status: 'stored', message: 'Saved', translatedPassages: 3, retainedOriginals: 1 }
    await render({ startState: { ...props.startState, checking: false, message: result.message, result } })
    const saved = container.querySelector('[role="status"]')!
    expect(saved.textContent).toContain('translation.status.partialTranslationSaved')
    expect(saved.textContent).toContain('3 translated, 1 kept')
    expect(saved.querySelector('[role="progressbar"]')).toBeNull()
    await render({ startState: { ...props.startState, result: { ...result, translatedPassages: 4, retainedOriginals: 0 } } })
    expect(saved.textContent).toContain('translation.status.translationComplete')
    expect(saved.textContent).toContain('4 translated, 0 kept')
  })

  it('shows the running book and Cancel together through preparation, even if the selection changes', async () => {
    await render({
      selectedDocument: { title: 'Another book', url: 'another.epub', format: 'epub' },
      startState: { ...props.startState, checking: true, documentTitle: 'Running book' },
    })
    const status = container.querySelector('[role="status"]')!
    expect(status.textContent).toContain('Running book')
    expect(status.textContent).not.toContain('Another book')
    expect(status.querySelector('.spinner')).not.toBeNull()
    expect(container.querySelector('select')).toBeNull()
    expect(status.closest('.translation-alert')?.contains(button('common.cancel'))).toBe(true)
    await click('common.cancel')
    expect(props.onCancelTranslation).toHaveBeenCalledOnce()
    await render({ startState: { ...props.startState, cancelling: true } })
    expect(button('translation.workbench.cancelling').disabled).toBe(true)
  })

  it('labels cancellation before the first native progress event', async () => {
    await render({ startState: { ...props.startState, terminalStatus: 'cancelled', message: 'Translation was cancelled.' } })
    expect(container.querySelector('.translation-alert strong')?.textContent).toBe('translation.progress.status.cancelled')
    expect(container.querySelector('.translation-alert')?.textContent).not.toContain('translation.status.translationFailed')
  })

  it('shows model transfer counts inside Setup and after closing, and clears them on completion', async () => {
    const trigger = button('translation.models.setup')
    trigger.focus()
    await act(async () => trigger.click())
    expect(container.querySelector('[role="dialog"]')?.getAttribute('aria-modal')).toBe('true')
    const progress = { modelId: hy.id, status: 'downloading', downloadedBytes: 30000000, totalBytes: 120000000, percent: 25, message: 'downloading' }
    await render({ modelInstallState: { installingModelId: hy.id, progress, result: null, message: 'downloading' } })
    const dialog = container.querySelector('[role="dialog"]')!
    expect(dialog.textContent).toContain('30 MB of 120 MB')
    expect(dialog.textContent).toContain('25%')
    expect(dialog.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('25')
    await act(async () => dialog.querySelector<HTMLButtonElement>('.app-dialog-close')!.click())
    expect(document.activeElement).toBe(trigger)
    expect(container.textContent).toContain('30 MB of 120 MB')
    await render({ modelInstallState: { ...props.modelInstallState, progress: { ...progress, totalBytes: 0 } } })
    expect(container.querySelector('.translation-alert .spinner')).not.toBeNull()
    expect(container.querySelector('[role="progressbar"]')).toBeNull()
    await render({ modelInstallState: { ...props.modelInstallState, progress: { ...progress, status: 'verifying', percent: 100 } } })
    expect(container.querySelector('.translation-alert')?.textContent).toContain('translation.status.verifyingModel')
    expect(container.querySelector('.translation-alert .spinner')).not.toBeNull()
    expect(container.querySelector('[role="progressbar"]')).toBeNull()
    await render({ modelInstallState: { ...props.modelInstallState, progress: { ...progress, status: 'installed' }, message: 'Installed' } })
    expect(container.querySelector('.translation-alert')).toBeNull()
  })

  it('confirms the stored size before removing an incomplete desktop model', async () => {
    const partial = { ...installed, installed: false, hasStoredFiles: true, installedBytes: 0, archiveBytes: 42000000 }
    await render({ modelStatuses: { [hy.id]: partial } })
    await click('translation.models.setup')
    await click('translation.models.remove')
    expect(container.querySelector('.app-dialog-header p')?.textContent).toContain('0 MB')
    expect(props.onRemoveTranslationModel).not.toHaveBeenCalled()
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(props.onRemoveTranslationModel).toHaveBeenCalledExactlyOnceWith(hy.id)
  })

  it('keeps explicit repair available for an partially downloaded model while protecting in-progress removal', async () => {
    const partial = { ...installed, modelId: hy.id, installed: false, hasStoredFiles: true, installing: true }
    await render({ modelStatuses: { [hy.id]: partial } })
    await click('translation.models.setup')
    const row = [...container.querySelectorAll('.translation-model-item')].find(r => r.textContent?.includes(hy.name))!
    expect(row.querySelector<HTMLButtonElement>('.translation-model-remove-btn')!.disabled).toBe(true)
    expect(row.querySelector<HTMLButtonElement>('.translation-model-install-btn')!.disabled).toBe(true)
    expect(button('translation.workbench.run').disabled).toBe(true)
    await render({ modelStatuses: { [hy.id]: { ...partial, installing: false } } })
    expect(row.querySelector<HTMLButtonElement>('.translation-model-remove-btn')!.disabled).toBe(false)
    await act(async () => row.querySelector<HTMLButtonElement>('.translation-model-install-btn')!.click())
    expect(props.onInstallTranslationModel).toHaveBeenCalledExactlyOnceWith(hy.id)
    // The hook retains terminal progress for its success message; it must not lock removal afterward.
    await render({
      modelStatuses: { [hy.id]: { ...partial, installed: true, installing: false } },
      modelInstallState: { ...props.modelInstallState, progress: { modelId: hy.id, status: 'installed', message: '', downloadedBytes: 42, totalBytes: 42, percent: 100 } },
    })
    expect(row.querySelector<HTMLButtonElement>('.translation-model-remove-btn')!.disabled).toBe(false)
  })

  it('prefills regional EPUB languages and scopes a manual override to the selected book', async () => {
    const french = { title: 'Premier livre', url: '/uploads/first.html', format: 'epub', language: 'FR-ca' }
    await render({
      selectedDocument: french, modelStatuses: { [hy.id]: installed },
      capabilities: { ...props.capabilities!, models: [{ ...hy, sourceLanguages: ['es', 'fr'] }] },
    })
    const source = container.querySelector('select')!
    expect(source.value).toBe('fr')
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({ sourceLanguage: 'fr' }), french.title)
    await act(async () => { source.value = 'es'; source.dispatchEvent(new Event('change', { bubbles: true })) })
    await render({ selectedDocument: { ...french } })
    expect(source.value).toBe('es')
    await render({ selectedDocument: { ...french, url: '/uploads/second.html' } })
    expect(source.value).toBe('fr')
    for (const language of [undefined, 'de-DE']) {
      await render({ selectedDocument: { ...french, url: '/uploads/other.html', language } })
      expect(source.value).toBe('es')
    }
  })

  it('requires installed weights and passes the chosen language to the native job', async () => {
    expect(button('translation.workbench.run').disabled).toBe(true)
    await render({ modelStatuses: { [hy.id]: installed } })
    const source = container.querySelector('select')!
    await act(async () => { source.value = 'es'; source.dispatchEvent(new Event('change', { bubbles: true })) })
    await click('translation.workbench.run')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledExactlyOnceWith({
      documentUrl: '/uploads/book.html', modelId: hy.id, sourceLanguage: 'es', targetLanguage: 'en', qualityMode: 'balanced', hardwareAcceleration: true, twoPassages: false,
    }, 'Book')
  })

  it('keeps unsupported documents out of the queue even when weights are installed', async () => {
    await render({ modelStatuses: { [hy.id]: installed }, selectedDocument: { title: 'PDF', url: 'file.pdf', format: 'pdf' } })
    expect(button('translation.workbench.run').disabled).toBe(true)
  })

  it('keeps saved documents accessible when the runtime has no supported model', async () => {
    const doc = savedDocument()
    await act(async () => root.unmount())
    root = createRoot(container)
    probeHardware.mockClear()
    await render({ capabilities: { ...props.capabilities!, platform: 'android', available: false, models: [] }, translatedDocuments: [doc] })
    expect(probeHardware).not.toHaveBeenCalled()
    expect(container.textContent).not.toContain('translation.documents.exportPair')
    expect(container.querySelector('.translation-selected-document')).toBeNull()
    expect(container.querySelector('.translation-model-list')).toBeNull()
    await click('common.view')
    expect(props.onOpenTranslatedDocument).toHaveBeenCalledExactlyOnceWith(doc.documentUrl)
  })
})

/** Model the native saved-row contract, independently of job completion status. */
function savedDocument(overrides: Partial<TranslatedDocumentInfo> = {}): TranslatedDocumentInfo {
  return {
    id: 'saved-one', title: 'Saved translation', documentUrl: '/uploads/saved-one.html',
    sourceDocumentUrl: '/uploads/source.html', sourceLanguage: 'fr', targetLanguage: 'en',
    modelId: hy.id, status: 'ready', createdAtMs: 1, updatedAtMs: 1, ...overrides,
  }
}

// Exercise the extracted view through its real parent to cover status and callback boundaries.
describe('saved-document presentation lifecycle', () => {
  it('exports the chosen variant without an installed model and handles dismissal and errors', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'second', title: 'Second translation' })
    await render({
      translatedDocuments: [first, second],
      capabilities: { ...props.capabilities!, available: false, models: [] },
    })
    const trigger = container.querySelector<HTMLButtonElement>('[aria-label="translation.documents.exportPair — Second translation"]')!
    let finish!: (saved: boolean) => void
    exportPair.mockImplementationOnce(() => new Promise<boolean>(resolve => { finish = resolve }))
    await act(async () => trigger.click())
    expect(exportPair).toHaveBeenCalledExactlyOnceWith(second.id)
    expect(trigger.disabled).toBe(true)
    await act(async () => finish(false))
    expect(trigger.disabled).toBe(false)
    expect(container.textContent).not.toMatch(/translation.documents.export(Saved|Failed)/)
    exportPair.mockResolvedValueOnce(true)
    await act(async () => trigger.click())
    expect(container.textContent).toContain('translation.documents.exportSaved')
    exportPair.mockRejectedValueOnce(new Error('Source unavailable'))
    await act(async () => trigger.click())
    expect(container.textContent).toContain('translation.documents.exportFailed')
    expect(container.textContent).not.toContain('translation.documents.exportSaved')
  })

  it('retries only the chosen partial variant using its saved source and settings', async () => {
    const small = { ...hy, id: 'hy-mt3-1.8b-q4-k-m', name: 'Hy-MT3 1.8B' }
    const doc = savedDocument({ modelId: small.id, qualityMode: 'balanced', retryableOriginals: 1, retainedOriginals: 2 })
    await render({ selectedDocument: { title: doc.title, url: doc.documentUrl, format: 'html' },
      capabilities: { ...props.capabilities!, models: [hy, small] },
      translatedDocuments: [doc], modelStatuses: { [hy.id]: installed, [small.id]: { ...installed, modelId: small.id } } })
    expect(container.textContent).not.toContain('translation.workbench.run')
    await click('translation.documents.retryOriginals')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
      documentUrl: doc.sourceDocumentUrl, retryVariantId: doc.id, sourceLanguage: doc.sourceLanguage,
      targetLanguage: doc.targetLanguage, qualityMode: 'balanced', modelId: doc.modelId, twoPassages: false,
    }), doc.title)
    await render({ translatedDocuments: [{ ...doc, retryableOriginals: null }] })
    expect(container.textContent).not.toContain('translation.documents.retryOriginals')
    expect(container.textContent).toContain('translation.documents.retryUnavailable')
  })

  it('keeps the retained count visible after reopening an exhausted draft', async () => {
    const doc = savedDocument({ retainedOriginals: 3, retryableOriginals: 0 })
    await render({ translatedDocuments: [doc] })
    expect(container.querySelector('.translation-document-item')?.textContent).toContain('Partial draft · 3 in French')
    expect(container.textContent).not.toContain('translation.documents.retryOriginals')
  })

  it.each(['ready', 'stored', 'needs-review'])('opens a saved %s result without a source, runtime or installed model', async status => {
    const doc = savedDocument({ status, modelId: 'removed-model' })
    await render({ selectedDocument: null, capabilities: null, modelStatuses: {}, translatedDocuments: [doc] })
    const row = container.querySelector('.translation-document-item')!
    expect(row.textContent).not.toContain('removed-model')
    expect([...row.querySelectorAll('button')].map(button => button.textContent)).toEqual(['common.view', 'common.delete'])
    expect(row.textContent).toContain('translation.documents.englishDraft')
    expect(row.textContent).toContain('French → English')
    await click('common.view')
    expect(props.onOpenTranslatedDocument).toHaveBeenCalledExactlyOnceWith(doc.documentUrl)
    expect(props.onStartTranslationPreflight).not.toHaveBeenCalled()
  })

  it('requires confirmation, restores focus on cancel and deletes only the chosen document', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'saved-two', title: 'Second translation', documentUrl: '/uploads/saved-two.html' })
    await render({ translatedDocuments: [first, second] })
    const trigger = container.querySelectorAll<HTMLButtonElement>('.translation-document-delete-btn')[1]
    trigger.focus()
    await act(async () => trigger.click())
    const dialog = container.querySelector<HTMLElement>('[role="dialog"]')!
    expect(dialog.getAttribute('aria-modal')).toBe('true')
    expect(document.getElementById(dialog.getAttribute('aria-labelledby')!)?.textContent).toBe('translation.confirmDelete.title')
    expect(document.getElementById(dialog.getAttribute('aria-describedby')!)?.textContent).toContain(second.title)
    expect(dialog.contains(document.activeElement)).toBe(true)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
    await act(async () => dialog.querySelector<HTMLButtonElement>('.app-dialog-cancel')!.click())
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(document.activeElement).toBe(trigger)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
    await act(async () => trigger.click())
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(props.onDeleteTranslatedDocument).toHaveBeenCalledExactlyOnceWith(second.id)
    expect(container.querySelector('[role="dialog"]')).toBeNull()
  })

  it('closes confirmation when refresh removes its target instead of deleting another row', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'saved-two', title: 'Second translation' })
    await render({ translatedDocuments: [first, second] })
    await act(async () => container.querySelector<HTMLButtonElement>('.translation-document-delete-btn')!.click())
    expect(container.querySelector('[role="dialog"]')).not.toBeNull()
    await render({ translatedDocuments: [second] })
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(container.querySelector('.translation-document-item')?.textContent).toContain(second.title)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
  })

  it('rebinds an open confirmation to refreshed metadata for the same ID', async () => {
    const doc = savedDocument()
    await render({ translatedDocuments: [doc] })
    await click('common.delete')
    await render({ translatedDocuments: [{ ...doc, title: 'Refreshed title' }] })
    const description = container.querySelector('.app-dialog-header p')!.textContent
    expect(description).toContain('Refreshed title')
    expect(description).not.toContain(doc.title)
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(props.onDeleteTranslatedDocument).toHaveBeenCalledExactlyOnceWith(doc.id)
  })

  it('keeps collapse state across parent updates and exposes the refreshed list on reopen', async () => {
    await render({ translatedDocuments: [savedDocument()] })
    expect(container.querySelectorAll('.panel-toggle')).toHaveLength(1)
    await click('translation.documents.title')
    const toggle = container.querySelector<HTMLButtonElement>('[aria-label="translation.documents.ariaLabel"] .panel-toggle')!
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    expect(container.querySelector('.translation-document-list')).toBeNull()
    const fresh = savedDocument({ title: 'Refreshed translation' })
    await render({ translatedDocuments: [fresh], loading: true })
    expect(toggle.getAttribute('aria-expanded')).toBe('false')
    await act(async () => toggle.click())
    expect(container.querySelector('.translation-document-item')?.textContent).toContain(fresh.title)
    await render({ translatedDocuments: [] })
    expect(container.querySelector('.translation-document-list')).toBeNull()
    expect(container.textContent).toContain('translation.documents.empty')
  })

  it('keeps a failed deletion retryable and displays the subsequent manager outcome', async () => {
    const doc = savedDocument()
    await render({ translatedDocuments: [doc] })
    await click('common.delete')
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    await render({ deleteState: { id: doc.id, deleted: false, bytesFreed: 0, message: 'Storage is busy' } })
    expect(container.querySelector('[role="status"]:has([aria-label="translation.status.dismissDelete"])')?.textContent).toContain('Storage is busy')
    expect(container.querySelector('.translation-document-item')).not.toBeNull()
    await act(async () => container.querySelector<HTMLButtonElement>('[aria-label="translation.status.dismissDelete"]')!.click())
    await click('common.delete')
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(props.onDeleteTranslatedDocument).toHaveBeenCalledTimes(2)
    expect(props.onDeleteTranslatedDocument).toHaveBeenLastCalledWith(doc.id)
    await render({ translatedDocuments: [], deleteState: { id: doc.id, deleted: true, bytesFreed: 10, message: 'Removed' } })
    expect(container.querySelector('.translation-document-item')).toBeNull()
    expect(container.querySelector('[role="status"]:has([aria-label="translation.status.dismissDelete"])')?.textContent).toContain('translation.status.documentDeleted')
  })

  it.each(['job', 'delete'])('dismissing %s status does not hide the other operation or new outcomes', async dismissed => {
    const jobId = 'completed-job'
    await render({
      translatedDocuments: [savedDocument()],
      startState: { ...props.startState, jobId, message: 'Job saved', result: { jobId, status: 'stored', message: 'Job saved' } },
      deleteState: { id: 'previous-document', deleted: true, bytesFreed: 10, message: 'Previous deleted' },
    })
    const jobSelector = '[aria-label="translation.status.dismissTranslation"]'
    const deleteSelector = '[aria-label="translation.status.dismissDelete"]'
    const dismissedSelector = dismissed === 'job' ? jobSelector : deleteSelector
    const otherSelector = dismissed === 'job' ? deleteSelector : jobSelector
    await act(async () => container.querySelector<HTMLButtonElement>(dismissedSelector)!.click())
    expect(container.querySelector(dismissedSelector)).toBeNull()
    expect(container.querySelector(otherSelector)).not.toBeNull()
    await render({ loading: true })
    expect(container.querySelector(dismissedSelector)).toBeNull()
    await render({
      startState: { ...props.startState, message: 'New job saved', result: { jobId: 'next-job', status: 'stored', message: 'New job saved' } },
      deleteState: { id: 'another-document', deleted: true, bytesFreed: 20, message: 'Another deleted' },
    })
    expect(container.querySelector(jobSelector)).not.toBeNull()
    expect(container.querySelector(deleteSelector)).not.toBeNull()
  })
})
