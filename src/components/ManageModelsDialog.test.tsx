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

async function render() {
  await act(async () => {
    root.render(<ManageModelsDialog translation={manager} onClose={onClose} onBack={onBack} />)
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
    deleteState: null,
    readerIsOriginal: false,
    showModelInstalledNotice: false,
    dismissModelInstalledNotice: vi.fn(),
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
    refresh: vi.fn(),
  }
})
afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

it('shows a removable partial pack and confirms its actual stored size before removal', async () => {
  await render()
  expect(container.querySelector('select')).toBeNull()
  await click('.translation-model-remove-btn')
  expect(container.querySelectorAll('[role="dialog"]')).toHaveLength(1)
  expect(container.querySelector('.app-dialog-header p')?.textContent).toContain('0 MB')
  await click('.app-dialog-actions .app-dialog-cancel')
  expect(manager.onRemoveTranslationModel).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(button('.translation-model-remove-btn'))
  await click('.translation-model-install-btn')
  expect(manager.onInstallTranslationModel).toHaveBeenCalledExactlyOnceWith(model.id)
  await click('.translation-model-remove-btn')
  await click('.app-dialog-danger')
  expect(manager.onRemoveTranslationModel).toHaveBeenCalledExactlyOnceWith(model.id)
  expect(container.querySelector('.translation-model-item')).not.toBeNull()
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
  expect(button('.translation-model-install-btn').disabled).toBe(true)
  expect(button('.translation-model-remove-btn').disabled).toBe(true)
  manager.modelInstallState = {
    installingModelId: '',
    progress: null,
    message: 'Network interrupted',
    result: null,
  }
  await render()
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Network interrupted')
  expect(button('.translation-model-install-btn').disabled).toBe(false)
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
  await click('.translation-model-remove-btn')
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
  expect(container.textContent).toContain('translation.models.installed')
  expect(button('.translation-model-remove-btn').disabled).toBe(false)
})

it('drops a removal confirmation if refreshed storage no longer contains the target', async () => {
  await render()
  await click('.translation-model-remove-btn')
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
  expect(button('.translation-model-remove-btn').disabled).toBe(false)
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
