// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TranslationPanel } from './TranslationPanel'
import { TranslateDocumentDialog, type TranslationSeedDocument } from './TranslateDocumentDialog'
import type { TranslatedDocumentInfo, TranslationModelInfo, TranslationModelStatus } from '../api/nativeTranslation'

const decideReview = vi.hoisted(() => vi.fn())
const getPage = vi.hoisted(() => vi.fn())
const probeHardware = vi.hoisted(() => vi.fn())
vi.mock('../api/nativeTranslation', async original => ({
  ...await original<typeof import('../api/nativeTranslation')>(),
  getTranslationHardware: probeHardware,
  decidePassageReview: decideReview,
  getLiveDraftPage: getPage,
}))

// Interpolate confirmation payloads so refresh tests can detect a stale document title.
vi.mock('react-i18next', async original => ({
  ...await original<typeof import('react-i18next')>(),
  useTranslation: () => ({
    t: (key: string, options?: { count?: number; language?: string; title?: string; device?: string; translated?: number; retained?: number }) => {
      if (key === 'translation.documents.partialDraft') return `Partial draft · ${options?.count} in ${options?.language}`
      if (key === 'translation.documents.retryOriginals') return `Retry (${options?.count})`
      if (key === 'translation.progress.extraFragments') return options?.count + ' additional fragments'
      if (key === 'translation.progress.coverage') return `${options?.translated} translated, ${options?.retained} kept`
      if (key === 'translation.hardware.onePassageSummary') return options?.device + ' · One Passage at a Time'
      if (key === 'translation.hardware.twoPassageSummary') return options?.device + ' · Up to Two Passages at a Time'
      if (key === 'translation.progress.retainedPassage') return 'Kept in the Original Language (' + options?.language + ')'
      if (key === 'translation.progress.device') return 'Using ' + options?.device
      if (key === 'translation.documents.exportLabel' || key === 'translation.confirmDelete.description') return `${key} ${options?.title ?? ''}`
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
const readerDocument = { title: 'Book', url: '/uploads/book.html', language: 'fr' }

async function renderRequest(
  document: TranslationSeedDocument = readerDocument,
  overrides: Partial<typeof props> = {},
  suspended = false,
) {
  props = { ...props, ...overrides }
  const modelInstallState = { installingModelId: '', message: '', progress: null, result: null }
  const modelRemoveState = { removingModelId: '', message: '', result: null }
  await act(async () => root.render(<TranslateDocumentDialog key={document.url} document={document}
    translation={{ ...props, modelInstallState, modelRemoveState }} suspended={suspended}
    onClose={() => {}} onManageModels={props.onManageModels} onViewProgress={() => {}} onViewSavedDraft={props.onOpenTranslatedDocument} />))
}

function button(text: string) {
  const found = [...container.querySelectorAll('button')].find(b => b.textContent?.includes(text))
  if (!found) throw new Error(`Missing button ${text}`)
  return found
}
async function click(text: string) { await act(async () => { button(text).click() }) }
function savedRow(index = 0) {
  return container.querySelectorAll<HTMLElement>('.translation-document-item')[index]
}

async function openActions(index = 0) {
  const trigger = savedRow(index).querySelector<HTMLButtonElement>('.saved-item-actions-trigger')!
  await act(async () => {
    trigger.focus()
    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))
  })
  return trigger
}

async function clickAction(label: string, index = 0) {
  await openActions(index)
  const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(item => item.textContent?.startsWith(label))!
  await act(async () => item.click())
}

async function openSaved(index = 0) {
  await act(async () => savedRow(index).querySelector<HTMLButtonElement>('.saved-item-main')!.click())
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('CSS', { escape: (value: string) => value.replace(/[^a-zA-Z0-9_-]/g, character => '\\' + character) })
  localStorage.clear()
  getPage.mockReset()
  probeHardware.mockReset().mockResolvedValue({ gpuName: 'Intel Arc', supportsTwoPassages: true })
  container = document.createElement('div'); document.body.append(container); root = createRoot(container)
  props = {
    capabilities: { available: true, backend: 'test', reason: '', platform: 'linux', defaultQualityMode: 'balanced', models: [hy] },
    checkpoints: [], onDiscardCheckpoint: vi.fn(), onDismissTranslationResult: vi.fn(),
    exportingDocumentId: '', error: '', loading: false, modelOperationBusy: false,
    modelStatuses: {},
    startState: { checking: false, cancelling: false, jobId: '', progress: null, result: null, message: '' }, translatedDocuments: [],
    onCancelTranslation: vi.fn(), onDeleteTranslatedDocument: vi.fn(), onExportTranslatedDocument: vi.fn(), onOpenTranslatedDocument: vi.fn(),
    onManageModels: vi.fn(), onTranslateText: vi.fn(), onStartTranslationPreflight: vi.fn(), refresh: vi.fn(),
  }
  await render()
})
afterEach(async () => { await act(async () => root.unmount()); container.remove(); vi.unstubAllGlobals() })

describe('Hy-MT3 desktop workbench', () => {
  it('shows the start instruction only in an idle empty list', async () => {
    expect(container.querySelector('.saved-media-empty h2')?.textContent).toBe('translation.documents.empty')
    expect(container.querySelector('.saved-media-empty p')?.textContent).toBe('translation.workbench.noDocument')
    await render({ startState: { ...props.startState, checking: true } })
    expect(container.textContent).not.toContain('translation.workbench.noDocument')
  })

  it('isolates mixed-direction titles in active jobs and saved checkpoints', async () => {
    const title = 'تقرير (Chapter 12) — 2026'
    await render({
      startState: {
        ...props.startState,
        checking: true,
        documentTitle: title,
      },
    })
    expect(container.querySelector('.translation-job-title > bdi')?.textContent).toBe(title)
    await render({
      startState: { ...props.startState, checking: false },
      checkpoints: [{
        title,
        completed: 2,
        total: 5,
        request: {
          documentUrl: readerDocument.url,
          modelId: hy.id,
          sourceLanguage: 'fr',
          targetLanguage: 'en',
          qualityMode: 'balanced',
        },
      }],
    })
    expect(container.querySelector('.translation-checkpoint strong > bdi')?.textContent).toBe(title)
    expect(container.querySelector('.translation-checkpoint .translation-saved-info > span')?.closest('bdi')).toBeNull()
  })

  it('uses the sole installed size and dispatches the chosen model when both are installed', async () => {
    const small = { ...hy, id: 'hy-mt3-1.8b-q4-k-m', name: 'Hy-MT3 1.8B', tier: 'compact' }
    const statuses = { [small.id]: { ...installed, modelId: small.id } }
    await renderRequest(readerDocument, { capabilities: { ...props.capabilities!, models: [hy, small] }, modelStatuses: statuses })
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({ modelId: small.id }), 'Book')
    await render({ modelStatuses: { ...statuses, [hy.id]: installed } })
    expect(container.querySelector('select:has(option[value="hy-mt3-1.8b-q4-k-m"])')).toBeNull()
    await click('translation.models.setup')
    const picker = container.querySelector<HTMLSelectElement>('[role="dialog"] select:has(option[value="hy-mt3-1.8b-q4-k-m"])')!
    expect(picker.value).toBe(hy.id)
    await act(async () => { picker.value = small.id; picker.dispatchEvent(new Event('change', { bubbles: true })) })
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-close')!.click())
    expect(localStorage.getItem('papercut.translationModel')).toBe(small.id)
    expect(button('translation.models.setup').textContent).toContain(small.name)
    await renderRequest()
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({ modelId: small.id }), 'Book')
  })

  it('shows the effective device and limit and remembers advanced settings across remounts', async () => {
    await click('translation.models.setup')
    const dialog = container.querySelector('[role="dialog"]')!
    expect(dialog.textContent).toContain('Intel Arc (GPU) · One Passage at a Time')
    const details = dialog.querySelector('details')!
    expect(details.open).toBe(false)
    details.querySelector('summary')!.click()
    const [acceleration, parallel] = details.querySelectorAll<HTMLInputElement>('input')
    expect(details.querySelector('#' + parallel.getAttribute('aria-describedby'))?.textContent)
      .toBe('translation.hardware.memoryFallback')
    expect(acceleration.checked).toBe(true)
    expect(parallel.checked).toBe(false)
    await act(async () => parallel.click())
    expect(dialog.textContent).toContain('Intel Arc (GPU) · Up to Two Passages at a Time')
    await act(async () => acceleration.click())
    expect(parallel.disabled).toBe(true)
    expect(dialog.textContent).toContain('CPU · One Passage at a Time')
    await act(async () => root.unmount())
    root = createRoot(container)
    await renderRequest(readerDocument, { modelStatuses: { [hy.id]: installed } })
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledWith(expect.objectContaining({
      hardwareAcceleration: false, twoPassages: false,
    }), 'Book')
    await render()
    await click('translation.models.setup')
    const reopened = container.querySelector('[role="dialog"]')!
    reopened.querySelector('summary')!.click()
    await act(async () => reopened.querySelector<HTMLInputElement>('input')!.click())
    expect(reopened.textContent).toContain('Intel Arc (GPU) · Up to Two Passages at a Time')
    await act(async () => reopened.querySelector<HTMLButtonElement>('.app-dialog-close')!.click())
    await renderRequest()
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenLastCalledWith(expect.objectContaining({
      hardwareAcceleration: true, twoPassages: true,
    }), 'Book')
  })

  it('announces a pending probe and falls back to one CPU passage if detection fails', async () => {
    await act(async () => root.unmount())
    root = createRoot(container)
    let fail!: () => void
    probeHardware.mockImplementation(() => new Promise((_resolve, reject) => { fail = reject }))
    await renderRequest(readerDocument, { modelStatuses: { [hy.id]: installed } })
    expect(button('translation.request.start').disabled).toBe(true)
    expect(container.querySelector('[role="status"]')?.textContent).toBe('translation.hardware.checking')
    await act(async () => fail())
    await click('translation.request.start')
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
    expect(dialog.textContent).toContain('CPU · One Passage at a Time')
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
    await renderRequest(readerDocument, { modelStatuses: { [hy.id]: installed } })
    await click('translation.request.start')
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
    expect(container.querySelector('[role="progressbar"]')?.hasAttribute('data-progress-sweeping')).toBe(true)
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
      retentionReason: index === 1 ? 'protected-destination' as const : undefined, formattingReview: index === 0,
      headingLevel: index === 0 ? 2 : undefined, readerPassagePath: `p:nth-of-type(${index + 1})`,
      runs: [{ text: 'Full passage ' + index + ' <script>', bold: true, italic: true, small: true,
        superscript: true, code: true, href: 'javascript:throw 1' }],
    }
  }
  it.each([['use', true], ['keep', false]] as const)('submits the %s choice for the displayed pair', async (label, english) => {
    const review = { id: 7, original: draftBlock(1), english: draftBlock(0) }
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true, progress: {
      ...runningProgress, status: 'awaiting-review', review,
    } } })
    const columns = container.querySelectorAll('.translation-review-columns > div')
    expect(container.querySelector('[role="progressbar"]')?.hasAttribute('data-progress-sweeping')).toBe(false)
    expect(columns[0].textContent).toContain('Full passage 1')
    expect(columns[1].textContent).toContain('Full passage 0')
    await click('translation.passageReview.' + label)
    expect(decideReview).toHaveBeenLastCalledWith('hy', 7, english)
    expect(button('translation.passageReview.keep').disabled).toBe(true)
  })
  it('fetches complete pages only when opened, appends in place, and continues at the visible passage', async () => {
    getPage.mockResolvedValueOnce({ total: 1, blocks: [{ ...draftBlock(0), listMarker: '8.' }] })
      .mockResolvedValueOnce({ total: 2, blocks: [{ ...draftBlock(1), listMarker: '•' }] })
    await render({ startState: { ...props.startState, jobId: 'hy', checking: true, progress: runningProgress } })
    expect(getPage).not.toHaveBeenCalled()
    const trigger = button('translation.progress.liveDraft')
    const actions = trigger.parentElement!
    expect(actions.contains(button('common.cancel'))).toBe(true)
    expect(actions.closest('.translation-alert')?.querySelector('[role="progressbar"]')).toBeTruthy()
    trigger.focus()
    await act(async () => trigger.click())
    expect(getPage).toHaveBeenCalledExactlyOnceWith('hy', 0, 32)
    const reader = container.querySelector<HTMLElement>('.translation-live-reader')!
    const activity = container.querySelector('.translation-live-activity')!
    expect(activity.textContent).toBe('translation.progress.status.translating')
    expect(activity.querySelector('.spinner')?.getAttribute('aria-hidden')).toBe('true')
    expect(reader.contains(activity)).toBe(false)
    const first = reader.firstElementChild!
    expect(first.querySelector('h2[lang="en"]')?.textContent).toBe('8. Full passage 0 <script>')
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
    expect(reader.lastElementChild?.textContent).toContain('Kept in the Original Language (French)')
    expect(reader.lastElementChild?.querySelector('p')?.textContent).toBe('• Full passage 1 <script>')
    expect(reader.lastElementChild?.textContent).toContain('translation.progress.retentionReasons.protected-destination')
    expect(button('common.cancel').disabled).toBe(false)
    await render({ startState: { ...props.startState, progress: { ...runningProgress, status: 'storing', liveDraftBlocks: 2 } } })
    expect(activity.textContent).toBe('translation.progress.status.storing')
    expect(reader.scrollTop).toBe(75)
    vi.spyOn(reader, 'getBoundingClientRect').mockReturnValue({ top: 0, bottom: 80 } as DOMRect)
    vi.spyOn(reader.children[1], 'getBoundingClientRect').mockReturnValue({ top: 0, bottom: 60 } as DOMRect)
    await render({ startState: { ...props.startState, checking: false, message: 'Saved',
      progress: { ...runningProgress, status: 'completed', completedSegments: 2, percent: 100, liveDraftBlocks: 2 },
      result: { jobId: 'hy', status: 'stored', message: 'Saved', documentUrl: '/uploads/saved.html' } } })
    expect(container.querySelector('.translation-live-activity')).toBeNull()
    expect(container.querySelector('.translation-job-card [role="progressbar"]')).toBeNull()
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

  it('selects a model before download and returns to Setup with its updated status', async () => {
    const small = { ...hy, id: 'hy-mt3-1.8b-q4-k-m', name: 'Hy-MT3 1.8B', tier: 'compact' }
    await render({ capabilities: { ...props.capabilities!, models: [hy, small] } })
    const summary = () => container.querySelector('.panel-setup-button-summary')?.textContent
    expect(summary()).toBe('🤖 Hy-MT3 · translation.models.downloadRequired')
    await click('translation.models.setup')
    const picker = container.querySelector<HTMLSelectElement>('[role="dialog"] select')!
    expect(picker.value).toBe(hy.id)
    expect(Array.from(picker.options, option => option.value)).toEqual([hy.id, small.id])
    const status = document.getElementById(picker.getAttribute('aria-describedby')!)
    expect(status?.textContent).toBe('translation.models.downloadRequired')
    await act(async () => { picker.value = small.id; picker.dispatchEvent(new Event('change', { bubbles: true })) })
    await click('common.manageModels')
    expect(props.onManageModels).toHaveBeenCalledOnce()
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    await render({ modelStatuses: { [hy.id]: installed, [small.id]: { ...installed, modelId: small.id, installed: false, installing: true } } })
    expect(summary()).toBe('🤖 Hy-MT3 1.8B · translation.status.downloadingModel')
    await render({ reopenSetupRequest: 1, modelStatuses: { [hy.id]: installed, [small.id]: { ...installed, modelId: small.id } } })
    const dialog = container.querySelector('[role="dialog"]')!
    expect(dialog.querySelector('select')?.value).toBe(small.id)
    expect(dialog.querySelector('.model-setup-state')?.textContent).toBe('translation.models.installed')
    expect(summary()).toBe('🤖 Hy-MT3 1.8B · ✓ translation.models.installed')
    expect(dialog.querySelector('.manage-models-install')).toBeNull()
  })

  it('prefills regional language metadata and carries the source choice through Manage Models', async () => {
    const french = { ...readerDocument, language: 'FR-ca' }
    await renderRequest(french)
    const source = container.querySelector('select')!
    expect(source.value).toBe('fr')
    expect(button('translation.request.start').disabled).toBe(true)
    await act(async () => { source.value = 'es'; source.dispatchEvent(new Event('change', { bubbles: true })) })
    await click('common.manageModels')
    expect(props.onManageModels).toHaveBeenCalledOnce()
    await renderRequest(french, {}, true)
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    await renderRequest(french, { modelStatuses: { [hy.id]: installed } })
    expect(container.querySelector('select')?.value).toBe('es')
    expect(container.querySelectorAll('select')).toHaveLength(1)
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledExactlyOnceWith({
      documentUrl: french.url, modelId: hy.id, sourceLanguage: 'es', targetLanguage: 'en',
      qualityMode: 'balanced', hardwareAcceleration: true, twoPassages: false,
    }, french.title)
  })

  it.each([undefined, 'de-DE'])('requires a source choice for missing or unsupported metadata (%s)', async language => {
    await renderRequest({ ...readerDocument, language }, { modelStatuses: { [hy.id]: installed } })
    const source = container.querySelector('select')!
    expect(source.value).toBe('')
    expect(button('translation.request.start').disabled).toBe(true)
    await act(async () => { source.value = 'es'; source.dispatchEvent(new Event('change', { bubbles: true })) })
    await click('translation.request.start')
    expect(props.onStartTranslationPreflight).toHaveBeenCalledWith(expect.objectContaining({ sourceLanguage: 'es' }), readerDocument.title)
  })

  it('keeps pasted text through model setup and a failed import, then starts the saved source once', async () => {
    const importText = vi.fn().mockRejectedValueOnce(new Error('Storage unavailable'))
      .mockResolvedValue(readerDocument)
    const dismiss = vi.fn()
    const show = async (installedModel: boolean, suspended = false) => {
      await act(async () => root.render(<TranslateDocumentDialog onImportText={importText}
        translation={{
          ...props, modelStatuses: installedModel ? { [hy.id]: installed } : {},
          modelInstallState: { installingModelId: '', message: '', progress: null, result: null },
          modelRemoveState: { removingModelId: '', message: '', result: null },
        }}
        suspended={suspended} onClose={dismiss} onManageModels={props.onManageModels}
        onViewProgress={() => {}} onViewSavedDraft={props.onOpenTranslatedDocument} />))
    }
    await click('translation.request.textTitle')
    expect(props.onTranslateText).toHaveBeenCalledOnce()
    await show(false)
    const text = 'La puerta está abierta.'
    const textarea = container.querySelector('textarea')!
    const source = container.querySelector('select')!
    expect(source.value).toBe('')
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(textarea, text)
      textarea.dispatchEvent(new Event('input', { bubbles: true }))
      source.value = 'es'
      source.dispatchEvent(new Event('change', { bubbles: true }))
    })
    expect(button('translation.request.textStart').disabled).toBe(true)
    await click('common.manageModels')
    await show(false, true)
    await show(true)
    expect(container.querySelector('textarea')?.value).toBe(text)
    expect(container.querySelector('select')?.value).toBe('es')
    expect(importText).not.toHaveBeenCalled()
    await click('translation.request.textStart')
    expect(container.querySelector('[role="alert"]')?.textContent).toBe('Storage unavailable')
    expect(container.querySelector('textarea')?.value).toBe(text)
    expect(props.onStartTranslationPreflight).not.toHaveBeenCalled()
    await click('translation.request.textStart')
    expect(importText).toHaveBeenLastCalledWith('library.pasteText.defaultTitle', text)
    expect(props.onStartTranslationPreflight).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ documentUrl: readerDocument.url, sourceLanguage: 'es', targetLanguage: 'en' }), readerDocument.title)
    expect(dismiss).toHaveBeenCalledOnce()
  })

  it('offers View Progress instead of starting over when a matching checkpoint exists', async () => {
    await renderRequest(readerDocument, { modelStatuses: { [hy.id]: installed }, checkpoints: [{
      title: readerDocument.title, completed: 2, total: 4,
      request: { documentUrl: readerDocument.url, modelId: hy.id, sourceLanguage: 'fr', targetLanguage: 'en', qualityMode: 'balanced' },
    }] })
    expect(button('translation.request.viewProgress')).toBeTruthy()
    expect(container.textContent).not.toContain('translation.request.start')
    expect(props.onStartTranslationPreflight).not.toHaveBeenCalled()
  })

  it('opens the saved draft when the same translation settings already exist', async () => {
    const draft = savedDocument({ sourceDocumentUrl: readerDocument.url, qualityMode: 'balanced' })
    await renderRequest(readerDocument, { modelStatuses: { [hy.id]: installed }, translatedDocuments: [draft] })
    expect(container.textContent).not.toContain('translation.request.start')
    await click('translation.request.viewSavedDraft')
    expect(props.onOpenTranslatedDocument).toHaveBeenCalledExactlyOnceWith(draft.documentUrl)
    expect(props.onStartTranslationPreflight).not.toHaveBeenCalled()
  })

  it('identifies a running retry before the first passage finishes', async () => {
    await render({ startState: { ...props.startState, checking: true, retryingOriginals: true, jobId: 'retry' } })
    expect(container.querySelector('.translation-job-summary strong')?.textContent).toBe('translation.status.retryInProgress')
    expect(container.textContent).not.toContain('translation.recovery.resume')
  })

  it('keeps saved documents accessible when the runtime has no supported model', async () => {
    const doc = savedDocument()
    await act(async () => root.unmount())
    root = createRoot(container)
    probeHardware.mockClear()
    await render({ capabilities: { ...props.capabilities!, platform: 'android', available: false, models: [] }, translatedDocuments: [doc] })
    expect(probeHardware).not.toHaveBeenCalled()
    expect(container.textContent).not.toContain('translation.documents.exportPair')
    expect(container.querySelector('.translation-checkpoint')).toBeNull()
    expect(container.querySelector('.translation-model-list')).toBeNull()
    await openSaved()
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
  it('exports the chosen variant without an installed model and shows a pending export', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'second', title: 'Second translation' })
    await render({
      translatedDocuments: [first, second],
      capabilities: { ...props.capabilities!, available: false, models: [] },
    })
    await clickAction('translation.documents.exportPair', 1)
    expect(props.onExportTranslatedDocument).toHaveBeenCalledExactlyOnceWith(second)
    await render({ exportingDocumentId: second.id })
    await openActions(1)
    expect(document.querySelector('[role="menuitem"][aria-disabled="true"]')?.textContent).toContain('common.exporting')
  })

  it('retries only the chosen partial variant using its saved source and settings', async () => {
    const small = { ...hy, id: 'hy-mt3-1.8b-q4-k-m', name: 'Hy-MT3 1.8B' }
    const doc = savedDocument({ modelId: small.id, qualityMode: 'balanced', retryableOriginals: 1, retainedOriginals: 2 })
    await render({ capabilities: { ...props.capabilities!, models: [hy, small] },
      translatedDocuments: [doc], modelStatuses: { [hy.id]: installed, [small.id]: { ...installed, modelId: small.id } } })
    expect(container.textContent).not.toContain('translation.request.start')
    const coverage = savedRow().querySelector('.translation-document-coverage')
    expect(coverage?.textContent).toBe('Partial draft · 2 in French')
    expect(coverage?.previousElementSibling?.textContent).toBe('🌐 French → English · 🤖 Hy-MT3 1.8B')
    await openActions()
    const actions = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')]
    expect(actions.map(action => action.textContent)).toEqual([
      'Retry (1)translation.documents.retryOriginalsHint', 'translation.documents.exportPairtranslation.documents.exportPairDescription · .zip', 'common.delete',
    ])
    await act(async () => actions[0].click())
    expect(props.onStartTranslationPreflight).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
      documentUrl: doc.sourceDocumentUrl, retryVariantId: doc.id, sourceLanguage: doc.sourceLanguage,
      targetLanguage: doc.targetLanguage, qualityMode: 'balanced', modelId: doc.modelId, twoPassages: false,
    }), doc.title)
    await render({ translatedDocuments: [{ ...doc, retryableOriginals: null }] })
    expect(container.textContent).not.toContain('Retry (')
    expect(container.textContent).toContain('translation.documents.retryUnavailable')
  })

  it('keeps the retained count visible after reopening an exhausted draft', async () => {
    const doc = savedDocument({ retainedOriginals: 3, retryableOriginals: 0 })
    await render({ translatedDocuments: [doc] })
    expect(savedRow().querySelector('.translation-document-coverage')?.textContent).toBe('Partial draft · 3 in French')
    await openActions()
    expect(document.querySelector('[role="menu"]')?.textContent).not.toContain('Retry (')
  })

  it.each(['ready', 'stored', 'needs-review'])('opens a saved %s result without a source, runtime or installed model', async status => {
    const doc = savedDocument({ status, modelId: 'removed-model' })
    await render({ capabilities: null, modelStatuses: {}, translatedDocuments: [doc] })
    const row = container.querySelector('.translation-document-item')!
    expect(row.textContent).not.toContain('removed-model')
    expect(row.querySelectorAll('button')).toHaveLength(2)
    const coverage = row.querySelector('.translation-document-coverage')
    expect(coverage?.textContent).toBe('translation.documents.englishDraft')
    expect(coverage?.previousElementSibling?.textContent).toBe('🌐 French → English')
    await openSaved()
    expect(props.onOpenTranslatedDocument).toHaveBeenCalledExactlyOnceWith(doc.documentUrl)
    expect(props.onStartTranslationPreflight).not.toHaveBeenCalled()
  })

  it('requires confirmation, restores focus on cancel and deletes only the chosen document', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'saved-two', title: 'Second translation', documentUrl: '/uploads/saved-two.html' })
    await render({ translatedDocuments: [first, second] })
    const trigger = savedRow(1).querySelector<HTMLButtonElement>('.saved-item-actions-trigger')!
    await clickAction('common.delete', 1)
    const dialog = container.querySelector<HTMLElement>('[role="dialog"]')!
    expect(dialog.getAttribute('aria-modal')).toBe('true')
    expect(document.getElementById(dialog.getAttribute('aria-labelledby')!)?.textContent).toBe('translation.confirmDelete.title')
    expect(document.getElementById(dialog.getAttribute('aria-describedby')!)?.textContent).toContain(second.title)
    expect(dialog.contains(document.activeElement)).toBe(true)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
    const cancel = dialog.querySelector<HTMLButtonElement>('.app-dialog-cancel')!
    expect(cancel.textContent).toBe('common.cancel')
    await act(async () => cancel.click())
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(document.activeElement).toBe(trigger)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
    await clickAction('common.delete', 1)
    await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(props.onDeleteTranslatedDocument).toHaveBeenCalledExactlyOnceWith(second.id)
    expect(container.querySelector('[role="dialog"]')).toBeNull()
  })

  it('closes confirmation when refresh removes its target instead of deleting another row', async () => {
    const first = savedDocument()
    const second = savedDocument({ id: 'saved-two', title: 'Second translation' })
    await render({ translatedDocuments: [first, second] })
    await clickAction('common.delete')
    expect(container.querySelector('[role="dialog"]')).not.toBeNull()
    await render({ translatedDocuments: [second] })
    expect(container.querySelector('[role="dialog"]')).toBeNull()
    expect(container.querySelector('.translation-document-item')?.textContent).toContain(second.title)
    expect(props.onDeleteTranslatedDocument).not.toHaveBeenCalled()
  })

  it('rebinds an open confirmation to refreshed metadata for the same ID', async () => {
    const doc = savedDocument()
    await render({ translatedDocuments: [doc] })
    await clickAction('common.delete')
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

  it('keeps completion inline and dismisses it through the translation manager', async () => {
    const jobId = 'completed-job'
    await render({
      translatedDocuments: [savedDocument()],
      startState: { ...props.startState, jobId, message: 'Job saved', result: { jobId, status: 'stored', message: 'Job saved' } },
    })
    const jobSelector = '.translation-job-card [aria-label="translation.status.dismissTranslation"]'
    await act(async () => container.querySelector<HTMLButtonElement>(jobSelector)!.click())
    expect(props.onDismissTranslationResult).toHaveBeenCalledOnce()
    await render({ startState: { ...props.startState, resultDismissed: true } })
    expect(container.querySelector(jobSelector)).toBeNull()
    expect(container.querySelector('.translation-document-item')).not.toBeNull()
  })
})
