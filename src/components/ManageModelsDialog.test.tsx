// @vitest-environment jsdom
import {
  act,
  type ComponentProps,
} from 'react'
import {
  createRoot,
  type Root,
} from 'react-dom/client'
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { ManageModelsDialog } from './ManageModelsDialog'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    i18n: { language: 'en' },
    t: (key: string, options?: Record<string, string>) => [key, ...Object.values(options ?? {})].join(' '),
  }),
}))

type Manager = ComponentProps<typeof ManageModelsDialog>['translation']
const model = {
  id: 'test',
  name: 'Model under test',
  available: true,
  engine: '',
  tier: 'compact',
  manifestState: '',
  sourceLanguages: ['fr'],
  targetLanguages: ['en'],
  defaultQualityMode: 'balanced',
  recommendedPlatforms: [],
  licenseNotes: '',
  sizeNotes: '',
  notes: '',
}
const status = {
  modelId: model.id,
  installed: false,
  installing: false,
  hasStoredFiles: true,
  installedBytes: 0,
  archiveBytes: 42000000,
  sha256: '',
  message: '',
  sourceUrl: '',
  sourceLabel: '',
}
let container: HTMLDivElement
let root: Root
let manager: Manager
const onClose = vi.fn()
const onBack = vi.fn()

type Downloads = Pick<ComponentProps<typeof ManageModelsDialog>, 'initialSection' | 'searchDownloads' | 'voiceDownloads' | 'showOcr' | 'mynaModel'>
async function render(downloads: Downloads = {}) {
  await act(async () => {
    root.render(<ManageModelsDialog translation={manager} onClose={onClose} onBack={onBack} {...downloads} />)
  })
}
function button(selector: string) {
  return container.querySelector<HTMLButtonElement>(selector)!
}
async function click(selector: string) {
  await act(async () => button(selector).click())
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
  manager = {
    loading: false,
    error: '',
    checkpoints: [],
    translatedDocuments: [],
    actionNotice: null,
    dismissActionNotice: vi.fn(),
    exportingDocumentId: '',
    readerIsOriginal: false,
    readerDraft: null,
    showModelInstalledNotice: false,
    dismissModelInstalledNotice: vi.fn(),
    onDismissTranslationResult: vi.fn(),
    capabilities: {
      available: true,
      backend: '',
      reason: '',
      platform: 'linux',
      defaultQualityMode: '',
      models: [model],
    },
    modelStatuses: { test: status },
    startState: {
      checking: false,
      cancelling: false,
      jobId: '',
      progress: null,
      message: '',
      result: null,
    },
    modelInstallState: {
      installingModelId: '',
      progress: null,
      result: null,
      message: '',
    },
    modelRemoveState: {
      removingModelId: '',
      result: null,
      message: '',
    },
    onInstallTranslationModel: vi.fn(),
    onRemoveTranslationModel: vi.fn(),
    onCancelTranslation: vi.fn(),
    onStartTranslationPreflight: vi.fn(),
    onDiscardCheckpoint: vi.fn(),
    onDeleteTranslatedDocument: vi.fn(),
    onExportTranslatedDocument: vi.fn(),
    refresh: vi.fn(),
  }
})
afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

it('lists translation models by full download size before install status arrives', async () => {
  const models = [515, 135, 873].map(size => ({
    ...model,
    id: String(size),
    name: String(size),
    downloadBytes: size,
  }))
  manager.capabilities = {
    ...manager.capabilities!,
    models,
  }
  await render()
  expect([...container.querySelectorAll('.manage-models-info strong')].map(el => el.textContent)).toEqual(['135', '515', '873'])
  expect(models[0].id).toBe('515')
})

it('shows a removable partial pack and confirms its actual stored size before removal', async () => {
  await render()
  expect(container.querySelector('.manage-models-categories')).toBeNull()
  expect(container.querySelector('.manage-models-info')?.textContent).toContain('translation.models.filesStored')
  expect(container.querySelector('.model-setup-state-installed')).toBeNull()
  for (const [selector, label] of [['.manage-models-install', 'common.download'], ['.manage-models-remove', 'common.removeModel']]) {
    const action = button(selector)
    expect(action.textContent).toBe(label)
    expect(action.getAttribute('aria-label')).toContain(model.name)
    expect(action.firstElementChild?.matches('svg[aria-hidden="true"][focusable="false"]')).toBe(true)
  }
  await click('.manage-models-remove')
  expect(container.querySelectorAll('[role="dialog"]')).toHaveLength(1)
  expect(container.querySelector('.app-dialog-header p')?.textContent).toContain('0 MB')
  await click('.app-dialog-actions .app-dialog-cancel')
  expect(manager.onRemoveTranslationModel).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(button('.manage-models-remove'))
  await click('.manage-models-install')
  expect(manager.onInstallTranslationModel).toHaveBeenCalledExactlyOnceWith(model.id)
  await click('.manage-models-remove')
  await click('.app-dialog-danger')
  expect(manager.onRemoveTranslationModel).toHaveBeenCalledExactlyOnceWith(model.id)
  expect(container.querySelector('.manage-models-row')).not.toBeNull()
})

it('shows current download progress, guards model actions, and releases the retry after failure', async () => {
  manager.modelInstallState = {
    installingModelId: model.id,
    result: null,
    message: '',
    progress: {
      modelId: model.id,
      status: 'downloading',
      message: '',
      percent: 25,
      downloadedBytes: 30000000,
      totalBytes: 120000000,
    },
  }
  await render()
  expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('25')
  expect(container.textContent).toContain('30 MB 120 MB')
  expect(button('.manage-models-install').disabled).toBe(true)
  expect(button('.manage-models-remove').disabled).toBe(true)
  manager.modelInstallState = {
    installingModelId: '',
    progress: null,
    message: 'Network interrupted',
    result: null,
  }
  await render()
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Network interrupted')
  expect(button('.manage-models-install').disabled).toBe(false)
  await click('.app-dialog-back')
  expect(onBack).toHaveBeenCalledOnce()
  await click('.app-dialog-close')
  expect(onClose).toHaveBeenCalledOnce()
})

it('keeps stored files removable on an unavailable runtime and guards confirmation during a job', async () => {
  manager.capabilities = {
    ...manager.capabilities!,
    available: false,
    models: [{
      ...model,
      available: false,
    }],
  }
  await render()
  expect(container.textContent).toContain('translation.status.unavailableReason')
  await click('.manage-models-remove')
  manager.startState = {
    ...manager.startState,
    checking: true,
  }
  await render()
  expect(button('.app-dialog-danger').disabled).toBe(true)
  await click('.app-dialog-danger')
  expect(manager.onRemoveTranslationModel).not.toHaveBeenCalled()
})

it('uses an indeterminate indicator while verifying and clears it after installation', async () => {
  const progress = {
    modelId: model.id,
    status: 'verifying',
    percent: 100,
    message: '',
    downloadedBytes: 42,
    totalBytes: 42,
  }
  manager.modelInstallState = {
    installingModelId: model.id,
    result: null,
    progress,
    message: '',
  }
  await render()
  expect(container.querySelector('[role="status"]')?.textContent).toContain('translation.status.verifyingModel')
  expect(container.querySelector('[role="progressbar"]')).toBeNull()
  manager.modelInstallState = {
    ...manager.modelInstallState,
    installingModelId: '',
    progress: {
      ...progress,
      status: 'installed',
    },
  }
  manager.modelStatuses = {
    test: {
      ...status,
      installed: true,
    },
  }
  await render()
  expect(container.querySelector('.manage-models-progress')).toBeNull()
  const badge = container.querySelector('.manage-models-heading .model-setup-state-installed')
  expect(badge?.textContent).toBe('translation.models.installed')
  expect(badge?.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  expect(button('.manage-models-remove').disabled).toBe(false)
})

it('drops a removal confirmation if refreshed storage no longer contains the target', async () => {
  await render()
  await click('.manage-models-remove')
  manager.modelStatuses = {}
  await render()
  expect(container.querySelector('.app-dialog-danger')).toBeNull()
  manager.modelStatuses = { test: status }
  await render()
  expect(container.querySelector('.app-dialog-danger')).toBeNull()
})

it('shows a removal failure and reports the actual bytes freed after a successful retry', async () => {
  manager.modelRemoveState = {
    removingModelId: '',
    result: null,
    message: 'Storage busy',
  }
  await render()
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Storage busy')
  expect(button('.manage-models-remove').disabled).toBe(false)
  manager.modelRemoveState = {
    removingModelId: '',
    result: {
      modelId: model.id,
      bytesFreed: 2000000,
      removed: true,
    },
    message: 'Removed',
  }
  await render()
  expect(container.querySelector('[role="status"]')?.textContent).toContain('2 MB')
})

it('opens the requested category and switches among available download controls', async () => {
  await render({
    initialSection: 'audio',
    searchDownloads: <button>Search download</button>,
    voiceDownloads: <button>Voice download</button>,
  })
  const categories = [...container.querySelectorAll<HTMLButtonElement>('.manage-models-categories button')]
  expect(categories.map(button => button.querySelector('[aria-hidden="true"]')?.textContent)).toEqual(['🔍', '🌐', '🎧'])
  expect(categories.map(button => button.querySelector('span:last-child')?.textContent)).toEqual([
    'common.modelCategories.search',
    'common.modelCategories.translation',
    'common.modelCategories.audio',
  ])
  expect(categories[2].getAttribute('aria-pressed')).toBe('true')
  expect(container.textContent).toContain('Voice download')
  expect(container.querySelector<HTMLElement>('.manage-models-group')?.hidden).toBe(true)
  await act(async () => categories[0].click())
  expect(container.textContent).toContain('Search download')
  expect(container.textContent).not.toContain('Voice download')
  await act(async () => categories[1].click())
  expect(container.querySelector<HTMLElement>('.manage-models-group')?.hidden).toBe(false)
  await click('.manage-models-remove')
  expect(container.querySelector('.manage-models-categories')).toBeNull()
  await click('.app-dialog-actions .app-dialog-cancel')
  expect(document.activeElement).toBe(button('.manage-models-remove'))
  await click('.app-dialog-back')
  expect(onBack).toHaveBeenCalledOnce()
})

it('falls back to an available category if the requested category has no controls', async () => {
  await render({
    initialSection: 'audio',
    searchDownloads: <button>Search download</button>,
  })
  expect(container.querySelectorAll('.manage-models-categories button')).toHaveLength(2)
  expect(container.textContent).toContain('Search download')
})

it('shows the built-in OCR engine in its own category', async () => {
  await render({
    showOcr: true,
    initialSection: 'ocr',
  })
  const category = container.querySelector('[aria-label="common.modelCategories.ocr"]')
  expect(category?.textContent).toContain('Tesseract')
  expect(category?.textContent).toContain('common.tesseractModelDescription')
  expect(category?.querySelector('button')).toBeNull()
})

it('keeps Tesseract visible while offering Myna as an optional OCR download', async () => {
  const mutate = vi.fn()
  await render({
    showOcr: true,
    initialSection: 'ocr',
    mynaModel: {
      status: {
        installed: false,
        hasFiles: false,
        downloadBytes: 24_000_000,
        downloadPending: false,
      },
      busy: undefined,
      stopping: false,
      error: '',
      progress: null,
      mutate,
      refresh: vi.fn(),
      cancel: vi.fn(),
    },
  })
  const category = container.querySelector('[aria-label="common.modelCategories.ocr"]')
  expect(category?.textContent).toContain('Tesseract')
  expect(category?.textContent).toContain('common.mynaModelDescription')
  await click('[aria-label="common.download: Myna"]')
  expect(mutate).toHaveBeenCalledWith('install')
})

it('keeps a failed Myna status check visible and retryable', async () => {
  const refresh = vi.fn()
  await render({
    showOcr: true,
    initialSection: 'ocr',
    mynaModel: {
      status: null,
      busy: undefined,
      stopping: false,
      error: '',
      progress: null,
      mutate: vi.fn(),
      refresh,
      cancel: vi.fn(),
    },
  })
  const category = '[aria-label="common.modelCategories.ocr"]'
  expect(container.querySelector(category)?.textContent).toContain('common.mynaStatusFailed')
  await click(category + ' .manage-models-actions button')
  expect(refresh).toHaveBeenCalledOnce()
})
