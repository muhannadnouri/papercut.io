// @vitest-environment jsdom
import {
  act,
  useEffect,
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
import {
  SearchModelDownloads,
  SearchModelSetup,
} from './SearchModelSetup'
import {
  useSemanticSearch,
  type ModelSelection,
  type ProviderStatus,
  type SemanticSearchController,
  type DownloadProgress,
} from '../../search-semantic/useSemanticSearch'
import { semanticSearchStatus } from '../../search-semantic/semanticSearchStatus'
import { invoke } from '@tauri-apps/api/core'
import {
  listen,
  type Event,
} from '@tauri-apps/api/event'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))
vi.mock('react-i18next', async (original) => ({
  ...await original<typeof import('react-i18next')>(),
  useTranslation: () => ({ t: (key: string) => key }),
}))

let root: Root
let container: HTMLDivElement
let semantic: SemanticSearchController
let provider: ProviderStatus
let resolveActivation: () => void
let rejectActivation: (error: Error) => void
let smallCache: { filesPresent: boolean;
  hasStoredFiles: boolean }
let baseCache: typeof smallCache
let downloadFormat: ModelSelection
let resolveDownload: () => void
let rejectDownload: (error: string) => void
let downloadJob: number
const downloadListeners = new Set<(event: Event<DownloadProgress>) => void>()
function downloadEvent(phase: DownloadProgress['phase'], error: string | null = null) {
  for (const listener of downloadListeners) {
    listener({
      event: 'search-embedding-download-progress',
      id: 0,
      payload: {
        jobId: `download-${downloadJob}`,
        format: downloadFormat,
        phase,
        downloadedBytes: 50,
        totalBytes: 100,
        error,
      },
    })
  }
}

let downloads: boolean
const manage = vi.fn()
const openSearch = vi.fn()
const prepared = vi.fn()
function Harness() {
  const controller = useSemanticSearch()
  useEffect(() => {
    semantic = controller
  }, [controller])
  return downloads
    ? <SearchModelDownloads semantic={controller} initialFormat={manage.mock.lastCall?.[0]} onSearchSettings={openSearch} onPrepared={prepared} />
    : <SearchModelSetup semantic={controller} focusFormat={prepared.mock.lastCall?.[0]} onManageModels={manage} />
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
  downloads = false
  smallCache = {
    filesPresent: true,
    hasStoredFiles: true,
  }
  baseCache = {
    filesPresent: false,
    hasStoredFiles: false,
  }
  downloadJob = 0
  downloadListeners.clear()
  vi.mocked(listen).mockImplementation(async (_, callback) => {
    const listener = callback as (event: Event<DownloadProgress>) => void
    downloadListeners.add(listener)
    return () => {
      downloadListeners.delete(listener)
    }
  })
  provider = {
    compiled: true,
    activeFormat: null,
    loadingFormat: null,
    downloadingFormat: null,
  }
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === 'search_embedding_status') {
      return { ...provider }
    }
    if (command === 'search_embedding_cache_status') {
      return [{
        format: 'float32',
        ...smallCache,
        expectedBytes: 465000000,
      }, {
        format: 'dynamic-int8',
        filesPresent: false,
        hasStoredFiles: false,
        expectedBytes: 135430819,
      }, {
        format: 'base-float32',
        ...baseCache,
        expectedBytes: 1100000000,
      }]
    }
    if (command === 'search_semantic_index_status') {
      return {
        running: false,
        cancelRequested: false,
        indexedDocuments: provider.activeFormat === 'base-float32' ? 0 : 2,
        eligibleDocuments: 2,
        passages: 100,
        hasStoredIndex: true,
        embeddedPassages: 0,
        reusedPassages: 0,
        error: null,
      }
    }
    if (command === 'search_embedding_download') {
      downloadJob++
      downloadFormat = (args as { format: ModelSelection }).format
      provider = {
        ...provider,
        downloadingFormat: downloadFormat,
      }
      downloadEvent('starting')
      return new Promise<void>((resolve, reject) => {
        resolveDownload = resolve
        rejectDownload = reject
      })
    }
    if (command === 'search_embedding_cancel_download') {
      return { ...provider }
    }
    if (command === 'search_embedding_configure') {
      if ((args as { format: string | null }).format === null) {
        provider = {
          ...provider,
          activeFormat: null,
          loadingFormat: null,
        }
        return
      }
      return new Promise<void>((resolve, reject) => {
        resolveActivation = resolve
        rejectActivation = reject
      })
    }
    throw new Error(`Unexpected IPC: ${command}`)
  })
  await act(() => root.render(<Harness />))
})

afterEach(async () => {
  await act(() => root.unmount())
  container.remove()
  vi.useRealTimers()
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

function toggle() {
  return container.querySelector<HTMLInputElement>('[role="switch"]')!
}
function phase() {
  return container.querySelector('.search-model-management > summary .search-model-phase')
}
function assertDescriptionsResolve() {
  for (const id of toggle().getAttribute('aria-describedby')?.split(' ') ?? []) {
    expect(document.getElementById(id)).not.toBeNull()
  }
}
function assertToggleRow(state: string) {
  const heading = container.querySelector<HTMLElement>('.search-semantic-setup h3')!
  expect(heading.textContent).toBe('settings.semantic.controlsTitle')
  expect(toggle().getAttribute('aria-labelledby')).toBe(heading.id)
  const status = container.querySelector<HTMLElement>('.search-semantic-setup label [role="status"]')
  expect(status).not.toBeNull()
  expect(status!.textContent).toBe(`settings.semantic.summary.${state}`)
  expect(status!.getAttribute('aria-live')).toBe('polite')
  expect(toggle().getAttribute('aria-describedby')?.split(' ')).toContain(status!.id)
  expect(container.querySelector('.search-semantic-setup > [role="status"]')).toBeNull()
  assertDescriptionsResolve()
}
async function enable() {
  await act(() => toggle().click())
}

it('announces activation once, keeps Off usable, then clears loading and exposes ready index controls', async () => {
  expect(toggle().disabled).toBe(false)
  expect(toggle().checked).toBe(false)
  assertDescriptionsResolve()
  await enable()
  expect(toggle().checked).toBe(true)
  expect(toggle().disabled).toBe(false)
  expect(phase()?.getAttribute('role')).toBe('status')
  expect(phase()?.getAttribute('aria-live')).toBe('polite')
  expect(phase()?.querySelector('.spinner')?.getAttribute('aria-hidden')).toBe('true')
  expect(container.textContent?.match(/settings.searchModel.loadingModel/g)).toHaveLength(1)
  assertToggleRow('loading')
  await act(() => {
    provider = {
      ...provider,
      activeFormat: 'float32',
    }
    resolveActivation()
  })
  expect(phase()).toBeNull()
  expect(container.querySelector('.search-model-management > summary')?.textContent).toContain('settings.searchModel.loaded')
  assertToggleRow('ready')
  expect(container.querySelector('.search-model-choice[aria-current="true"]')?.textContent).toContain('settings.searchModel.active')
  expect(baseRow().disabled).toBe(false)
  expect(baseRow().textContent).toContain('common.download')
  expect(container.querySelector('.search-library-index')?.textContent).toContain('settings.semantic.indexReady')
  // Settings without the switch still need their compact readiness summary.
  expect(semanticSearchStatus(semantic)).toBe('ready')
})

it('replaces loading with the retained activation error and an enabled Retry action', async () => {
  await enable()
  await act(() => rejectActivation(new Error('Invalid model file')))
  expect(phase()).toBeNull()
  assertToggleRow('fallback')
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Invalid model file')
  const retry = [...container.querySelectorAll<HTMLButtonElement>('button')].find(button => button.textContent === 'settings.semantic.retry')!
  expect(retry.disabled).toBe(false)
  expect(toggle().checked).toBe(true)
  assertDescriptionsResolve()
  await act(() => retry.click())
  expect(phase()).not.toBeNull()
  expect(container.querySelector('[role="alert"]')).toBeNull()
  await act(() => resolveActivation())
})

it('clears loading on disable and ignores the late activation completion', async () => {
  await enable()
  await act(() => toggle().click())
  expect(toggle().checked).toBe(false)
  expect(phase()).toBeNull()
  expect(container.querySelector('.search-semantic-setup [role="status"]')?.textContent).toBe('settings.semantic.summary.off')
  assertDescriptionsResolve()
  await act(() => resolveActivation())
  expect(toggle().checked).toBe(false)
  expect(phase()).toBeNull()
  expect(semanticSearchStatus(semantic)).toBe('off')
})

it('keeps native loading feedback after activation IPC settles, while download work keeps its separate status', async () => {
  vi.useFakeTimers()
  await enable()
  await act(() => {
    provider = {
      ...provider,
      loadingFormat: 'float32',
    }
    resolveActivation()
  })
  expect(phase()).not.toBeNull()
  expect(toggle().disabled).toBe(false)
  await act(() => toggle().click())
  provider = {
    ...provider,
    loadingFormat: null,
    downloadingFormat: 'float32',
  }
  await act(() => semantic.refresh())
  expect(phase()).toBeNull()
  expect(toggle().disabled).toBe(true)
  await act(() => vi.advanceTimersByTimeAsync(1000))
  expect(container.querySelector('.search-download-progress')).toBeNull()
  downloads = true
  await reopen()
  expect(container.querySelector('.search-download-progress')?.textContent).toContain('settings.searchModel.verifying')
})

function button(key: string) {
  return [...container.querySelectorAll<HTMLButtonElement>('button')].find(item => item.textContent === key)
}
async function reopen() {
  await act(() => root.unmount())
  root = createRoot(container)
  await act(() => root.render(<Harness />))
}
function fileRow(id = 'float32') {
  return container.querySelector<HTMLElement>(`.search-model-file-row[data-format="${id}"]`)!
}
async function expandFiles(id = 'float32') {
  await act(() => fileRow(id).querySelector('button')!.click())
}
async function startDownload() {
  downloads = true
  smallCache.filesPresent = false
  smallCache.hasStoredFiles = false
  await reopen()
  await expandFiles()
  expect(button('settings.searchModel.download')?.disabled).toBe(true)
  await act(() => container.querySelector<HTMLInputElement>('.search-model-consent input')!.click())
  await act(() => button('settings.searchModel.download')!.click())
}
function downloadCalls() {
  return vi.mocked(invoke).mock.calls.filter(([command]) => command === 'search_embedding_download')
}

it.each([true, false])('keeps cancellation local and guarded through cleanup (terminal event: %s)', async (withEvent) => {
  vi.useFakeTimers()
  await startDownload()
  const cancel = button('settings.searchModel.cancel')!
  expect(cancel.classList.contains('search-remove-confirm')).toBe(false)
  expect(cancel.firstElementChild?.tagName.toLowerCase()).toBe('svg')
  expect(cancel.firstElementChild?.getAttribute('aria-hidden')).toBe('true')
  expect(cancel.firstElementChild?.getAttribute('focusable')).toBe('false')
  await act(() => cancel.click())
  await act(() => cancel.click())
  expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === 'search_embedding_cancel_download')).toHaveLength(1)
  expect(container.querySelector('.search-removal-confirmation')).toBeNull()
  expect(button('settings.searchModel.cancel')?.disabled).toBe(true)
  expect(container.querySelector('[role="switch"]')).toBeNull()
  expect(fileRow().textContent).not.toContain('settings.searchModel.cancelled')
  expect(downloadCalls()).toHaveLength(1)
  await act(() => {
    provider = {
      ...provider,
      downloadingFormat: null,
    }
    smallCache.hasStoredFiles = true
    if (withEvent) {
      downloadEvent('cancelled', 'Embedding download cancelled')
    }
    rejectDownload('Embedding download cancelled')
  })
  // Native polling reconciles the controller even when its terminal event is missed.
  await act(() => vi.advanceTimersByTimeAsync(1000))
  const panel = container.querySelector('.search-model-setup')!
  expect([...panel.querySelectorAll('[role="status"]')].filter(item => item.textContent === 'settings.searchModel.cancelled')).toHaveLength(1)
  expect(container.textContent).not.toContain('Embedding download cancelled')
  expect(container.querySelector('[role="alert"]')).toBeNull()
  expect(button('common.retry')).toBeUndefined()
  expect(panel.querySelector('.search-model-consent')).toBeNull()
  expect(button('settings.searchModel.download')).toBeUndefined()
  expect(button('common.removeModel')?.disabled).toBe(false)
  expect(downloadCalls()).toHaveLength(1)
  expect(vi.mocked(invoke).mock.calls.some(([command]) => command === 'search_embedding_configure')).toBe(false)
})

it('groups storage guidance and distinguishes stored, pending and explicitly verified files without activation', async () => {
  const guidance = container.querySelector('.search-model-guidance')!
  expect(guidance.textContent).toBe('settings.searchModel.switchHint')
  expect(guidance.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  expect(guidance.querySelector('svg')?.getAttribute('focusable')).toBe('false')
  expect(guidance.getAttribute('role')).toBeNull()
  downloads = true
  await reopen()
  expect(container.querySelector('select')).toBeNull()
  expect(button('settings.searchModel.verify')).toBeUndefined()
  await expandFiles()
  expect(button('common.removeModel')).toBeDefined()
  await act(() => button('settings.searchModel.verify')!.click())
  expect(document.activeElement).toBe(container.querySelector('input[type=checkbox]'))
  const metadata = container.querySelector('.search-model-metadata')!
  expect(metadata.querySelector('dt')?.textContent).toBe('settings.searchModel.downloadSize')
  expect(metadata.querySelector('dd')?.textContent).toContain('444 MB')
  expect(metadata.querySelector('dd .search-model-reserve')?.textContent).toBe('settings.searchModel.reserve')
  const fileStatus = () => fileRow().querySelector('small[role="status"]')
  expect(fileStatus()?.textContent).toBe('settings.searchModel.downloaded')
  expect(fileStatus()?.querySelector('svg')).toBeNull()
  expect(button('common.verify')?.disabled).toBe(true)
  expect(downloadCalls()).toHaveLength(0)

  await act(() => container.querySelector<HTMLInputElement>('.search-model-consent input')!.click())
  await act(() => button('common.verify')!.click())
  expect(fileStatus()).toBeNull()
  expect(container.querySelector('.search-model-verified')).toBeNull()
  await act(() => {
    provider = {
      ...provider,
      downloadingFormat: null,
    }
    downloadEvent('installed')
    resolveDownload()
  })
  const verified = fileStatus()!
  expect(verified.textContent).toBe('settings.searchModel.verified')
  expect(verified.classList.contains('search-model-verified')).toBe(true)
  expect(verified.getAttribute('role')).toBe('status')
  expect(verified.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  expect(verified.querySelector('svg')?.getAttribute('focusable')).toBe('false')
  expect(semantic.enabled).toBe(false)
  expect(semantic.provider?.activeFormat).toBeNull()
  expect(vi.mocked(invoke).mock.calls.some(([command]) => ['search_embedding_configure', 'search_semantic_index_build'].includes(command))).toBe(false)
  expect(button('common.verify')).toBeUndefined()
  await expandFiles('dynamic-int8')
  expect(container.querySelector('.search-model-verified')).toBeNull()
  await expandFiles()
  expect(fileStatus()?.textContent).toBe('settings.searchModel.downloaded')
  await reopen()
  expect(fileStatus()?.textContent).toBe('settings.searchModel.downloaded')
  expect(container.querySelector('.search-model-verified')).toBeNull()
  expect(downloadCalls()).toHaveLength(1)
})

it('keeps real download failure and Retry in the model panel, even after a cancellation request', async () => {
  await startDownload()
  await act(() => button('settings.searchModel.cancel')!.click())
  const diagnostic = 'Embedding download unavailable: connection cancelled by proxy'
  await act(() => {
    provider = {
      ...provider,
      downloadingFormat: null,
    }
    downloadEvent('failed', diagnostic)
    rejectDownload(diagnostic)
  })
  const panel = container.querySelector('.search-model-setup')!
  expect(panel.querySelector('[role="alert"]')?.textContent).toBe(diagnostic)
  expect(panel.querySelector('.search-model-verified')).toBeNull()
  expect(container.querySelectorAll('[role="alert"]')).toHaveLength(1)
  expect(panel.contains(button('common.retry')!)).toBe(true)
  expect(panel.textContent).not.toContain('settings.searchModel.cancelled')
  await act(() => button('common.retry')!.click())
  expect(fileRow().querySelector('[role="alert"]')?.textContent).toBe(diagnostic)
  expect(button('settings.searchModel.download')?.disabled).toBe(true)
  expect(downloadCalls()).toHaveLength(1)
  await act(() => container.querySelector<HTMLInputElement>('.search-model-consent input')!.click())
  await act(() => button('settings.searchModel.download')!.click())
  expect(downloadCalls()).toHaveLength(2)
  expect(container.querySelector('[role="alert"]')).toBeNull()
  await act(() => {
    provider = {
      ...provider,
      downloadingFormat: null,
    }
    smallCache.filesPresent = true
    smallCache.hasStoredFiles = true
    downloadEvent('installed')
    resolveDownload()
  })
  expect(fileRow().textContent).toContain('settings.searchModel.verified')
  expect(semantic.enabled).toBe(false)
})

it('keeps setup recovery available when the initial cache-status read cannot open the model panel', async () => {
  const invokeNormally = vi.mocked(invoke).getMockImplementation()!
  let unavailable = true
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === 'search_embedding_cache_status' && unavailable) {
      throw new Error('Cache status unavailable')
    }
    return invokeNormally(command, args, options)
  })
  await reopen()
  expect(container.querySelector('.search-model-management')).toBeNull()
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Cache status unavailable')
  expect(button('common.retry')?.disabled).toBe(false)
  unavailable = false
  await act(() => button('common.retry')!.click())
  expect(container.querySelector('.search-model-management')).not.toBeNull()
  expect(container.querySelector('[role="alert"]')).toBeNull()
  expect(downloadCalls()).toHaveLength(0)
})

it.each([
  {
    outcome: 'Semantic indexing cancelled',
    readyDocuments: 1,
    expected: 'needsIndex',
  },
  {
    outcome: 'Semantic indexing cancelled',
    readyDocuments: 2,
    expected: 'ready',
  },
  {
    outcome: 'Disk full',
    readyDocuments: 1,
    expected: 'fallback',
  },
  {
    outcome: 'Semantic indexing cancelled: cleanup failed',
    readyDocuments: 1,
    expected: 'fallback',
  },
] as const)('retains checkpoints after Stop and derives $expected from $outcome ($readyDocuments ready)', async ({ outcome, readyDocuments, expected }) => {
  const normally = vi.mocked(invoke).getMockImplementation()!
  const index = {
    running: false,
    cancelRequested: false,
    indexedDocuments: 0,
    eligibleDocuments: 2,
    passages: 0,
    hasStoredIndex: true,
    embeddedPassages: 0,
    reusedPassages: 0,
    error: null as string | null,
  }
  let rejectBuild!: (error: string) => void
  let resolveBuild!: () => void
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === 'search_semantic_index_status') {
      return { ...index }
    }
    if (command === 'search_semantic_index_build') {
      index.running = true
      index.error = null
      return new Promise<void>((resolve, reject) => {
        resolveBuild = resolve
        rejectBuild = reject
      })
    }
    if (command === 'search_semantic_index_cancel') {
      index.cancelRequested = true
      return
    }
    return normally(command, args, options)
  })
  await enable()
  await act(() => {
    provider = {
      ...provider,
      activeFormat: 'float32',
    }
    resolveActivation()
  })
  await act(() => button('settings.semantic.build')!.click())
  index.passages = 20
  index.indexedDocuments = readyDocuments
  index.embeddedPassages = 15
  index.reusedPassages = 5
  await act(() => semantic.refresh())
  await act(() => button('settings.semantic.stop')!.click())
  expect(semantic.busy).toBe(true)
  expect(button('settings.semantic.stop')?.disabled).toBe(true)
  expect(container.querySelector('.search-library-index')?.textContent).not.toContain('settings.semantic.activity.cancelled')
  await act(() => {
    index.running = false
    index.error = outcome
    rejectBuild(outcome)
  })
  expect(semantic.busy).toBe(false)
  expect(semantic.index?.passages).toBe(20)
  expect(semantic.index?.indexedDocuments).toBe(readyDocuments)
  expect(semanticSearchStatus(semantic)).toBe(expected)
  const panel = container.querySelector('.search-library-index')!
  if (expected === 'fallback') {
    expect(semantic.error).toBe(outcome)
    expect(semantic.activityNotice).toBe('failed')
    expect(container.querySelector('[role="alert"]')?.textContent).toBe(outcome)
    expect(container.textContent).not.toContain('settings.semantic.activity.cancelled')
  } else {
    expect(semantic.error).toBe('')
    expect(semantic.activityNotice).toBe('cancelled')
    expect(container.querySelector('[role="alert"]')).toBeNull()
    expect([...panel.querySelectorAll('[role="status"]')].filter(item => item.textContent === 'settings.semantic.activity.cancelled')).toHaveLength(1)
    expect(container.textContent).not.toContain('settings.semantic.summary.fallback')
    expect(button('settings.semantic.update')?.disabled).toBe(expected === 'needsIndex' ? false : undefined)
    expect(panel.querySelector('.search-index-attention') !== null).toBe(expected === 'needsIndex')
    await act(() => semantic.refresh())
    expect(semanticSearchStatus(semantic)).toBe(expected)
  }
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'search_semantic_index_build')).toHaveLength(1)
  if (expected === 'needsIndex') {
    await act(() => button('settings.semantic.update')!.click())
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'search_semantic_index_build')).toHaveLength(2)
    await act(() => {
      index.running = false
      index.indexedDocuments = 2
      resolveBuild()
    })
    expect(semanticSearchStatus(semantic)).toBe('ready')
    expect(semantic.error).toBe('')
    expect(container.textContent).not.toContain('settings.semantic.activity.cancelled')
  }
})

it('keeps the switch name and row interaction stable across coverage, native work and status recovery', async () => {
  assertToggleRow('off')
  const titleId = toggle().getAttribute('aria-labelledby')
  await act(() => container.querySelector<HTMLElement>('.search-semantic-setup label [role="status"]')!.click())
  assertToggleRow('loading')
  expect(toggle().checked).toBe(true)
  expect(toggle().disabled).toBe(false)
  await act(() => {
    provider = {
      ...provider,
      activeFormat: 'float32',
    }
    resolveActivation()
  })
  assertToggleRow('ready')
  const normally = vi.mocked(invoke).getMockImplementation()!
  const index = {
    ...semantic.index!,
    indexedDocuments: 1,
  }
  let statusUnavailable = false
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === 'search_semantic_index_status') {
      if (statusUnavailable) {
        throw new Error('Index status unavailable')
      }
      return { ...index }
    }
    return normally(command, args, options)
  })
  await act(() => semantic.refresh())
  assertToggleRow('needsIndex')
  index.running = true
  await act(() => semantic.refresh())
  assertToggleRow('indexing')
  index.cancelRequested = true
  await act(() => semantic.refresh())
  assertToggleRow('cancelling')
  index.running = false
  index.cancelRequested = false
  statusUnavailable = true
  await act(() => semantic.refresh())
  assertToggleRow('statusUnavailable')
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('Index status unavailable')
  statusUnavailable = false
  index.indexedDocuments = 2
  await act(() => button('settings.semantic.retryStatus')!.click())
  assertToggleRow('ready')
  expect(container.querySelector('[role="alert"]')).toBeNull()
  expect(toggle().getAttribute('aria-labelledby')).toBe(titleId)
  await act(() => container.querySelector<HTMLElement>('.search-semantic-setup label [role="status"]')!.click())
  assertToggleRow('off')
  expect(toggle().checked).toBe(false)
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'search_embedding_configure')).toHaveLength(2)
  expect(vi.mocked(invoke).mock.calls.some(([cmd]) => ['search_embedding_download', 'search_semantic_index_build'].includes(cmd))).toBe(false)
})

it('keeps the missing-model warning tied to the stable switch and blocks status-label clicks without consent or files', async () => {
  smallCache.filesPresent = false
  smallCache.hasStoredFiles = false
  await reopen()
  assertToggleRow('off')
  const warning = container.querySelector<HTMLElement>('.search-semantic-setup .search-model-attention')!
  expect(warning.textContent).toBe('settings.semantic.downloadFirst')
  expect(toggle().getAttribute('aria-describedby')?.split(' ')).toContain(warning.id)
  expect(toggle().disabled).toBe(true)
  await act(() => container.querySelector<HTMLElement>('.search-semantic-setup label [role="status"]')!.click())
  expect(toggle().checked).toBe(false)
  expect(vi.mocked(invoke).mock.calls.some(([cmd]) => ['search_embedding_configure', 'search_embedding_download', 'search_semantic_index_build'].includes(cmd))).toBe(false)
})

const changeModel = 'settings.searchModel.confirmChange'
function baseRow() {
  return container.querySelector<HTMLButtonElement>('.search-model-choice[value="base-float32"]')!
}
async function pickBase() {
  baseRow().closest('details')!.open = true
  baseRow().focus()
  await act(() => baseRow().click())
}
async function activateSmall() {
  await enable()
  await act(() => {
    provider.activeFormat = 'float32'
    resolveActivation()
  })
  assertToggleRow('ready')
}

it('downloads Base separately, waits for unload and cleanup, then needs explicit activation and indexing', async () => {
  await activateSmall()
  await pickBase()
  expect(manage).toHaveBeenCalledWith('base-float32')
  expect(downloadCalls()).toHaveLength(0)
  downloads = true
  await act(() => root.render(<Harness />))
  expect(container.querySelector('select')).toBeNull()
  expect(fileRow('base-float32').querySelector('button')?.getAttribute('aria-expanded')).toBe('true')
  expect(fileRow().querySelector('button')).toBeNull()
  await act(() => container.querySelector<HTMLInputElement>('.search-model-consent input')!.click())
  await act(() => button('settings.searchModel.download')!.click())
  expect(downloadCalls()).toEqual([['search_embedding_download', { format: 'base-float32' }]])
  await act(() => {
    baseCache.filesPresent = true
    baseCache.hasStoredFiles = true
    provider.downloadingFormat = null
    downloadEvent('installed')
    resolveDownload()
  })
  expect(fileRow('base-float32').textContent).toContain('settings.searchModel.verified')
  expect(prepared).toHaveBeenCalledWith('base-float32')
  expect(semantic.format).toBe('float32')
  await act(() => button('search.conceptual.openSettings')!.click())
  expect(openSearch).toHaveBeenCalledOnce()
  downloads = false
  await act(() => root.render(<Harness />))
  assertToggleRow('ready')
  expect(semantic.format).toBe('float32')
  expect(provider.activeFormat).toBe('float32')
  expect(document.activeElement).toBe(baseRow())
  expect(baseRow().textContent).toContain('settings.searchModel.downloaded')
  await pickBase()
  const dialog = container.querySelector('[role="dialog"]')!
  expect(dialog.textContent).toContain('multilingual-e5-small')
  expect(dialog.textContent).toContain('multilingual-e5-base')
  expect(dialog.textContent).toContain('settings.searchModel.changeIndex')
  expect(dialog.contains(document.activeElement)).toBe(true)
  await act(() => button('common.cancel')!.click())
  expect(document.activeElement).toBe(baseRow())
  assertToggleRow('ready')
  await pickBase()
  vi.useFakeTimers()
  const change = button(changeModel)!
  let finishDisable!: () => void
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<void>((resolve) => {
    finishDisable = resolve
  }))
  await act(() => {
    change.click()
    change.click()
  })
  assertToggleRow('disabling')
  expect(baseRow().disabled).toBe(true)
  expect(semantic.format).toBe('float32')
  // Hold the cache poll that observed Small until after native cleanup.
  const invokeNormally = vi.mocked(invoke).getMockImplementation()!
  let finishPoll!: () => void
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === 'search_embedding_cache_status') {
      vi.mocked(invoke).mockImplementation(invokeNormally)
      await new Promise<void>((resolve) => {
        finishPoll = resolve
      })
    }
    return invokeNormally(command, args, options)
  })
  await act(() => vi.advanceTimersByTimeAsync(1000))
  await act(() => {
    provider.activeFormat = null
    provider.loadingFormat = 'float32'
    finishDisable()
  })
  expect(baseRow().disabled).toBe(true)
  expect(semantic.format).toBe('float32')
  provider.loadingFormat = null
  await act(() => semantic.refresh())
  expect(semantic.format).toBe('float32')
  await act(() => finishPoll())
  expect(document.activeElement).toBe(toggle())
  expect(semantic.format).toBe('base-float32')
  expect(toggle().checked).toBe(false)
  expect(provider.activeFormat).toBeNull()
  await enable()
  await act(() => {
    provider.activeFormat = 'base-float32'
    resolveActivation()
  })
  assertToggleRow('needsIndex')
  expect(button('settings.semantic.update')?.disabled).toBe(false)
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'search_embedding_configure')).toEqual([
    ['search_embedding_configure', { format: 'float32' }],
    ['search_embedding_configure', { format: null }],
    ['search_embedding_configure', { format: 'base-float32' }],
  ])
  expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === 'search_semantic_index_build')).toBe(false)
})

async function startWithBothModels() {
  baseCache.filesPresent = true
  baseCache.hasStoredFiles = true
  await activateSmall()
}

it('keeps the old preference after failure and drops a pending choice when leaving Search', async () => {
  await startWithBothModels()
  await pickBase()
  vi.mocked(invoke).mockRejectedValueOnce(new Error('Unload failed'))
  await act(() => button(changeModel)!.click())
  expect(container.textContent).toContain('Unload failed')
  expect(document.activeElement).toBe(baseRow())
  expect(semantic.format).toBe('float32')
  expect(provider.activeFormat).toBe('float32')
  await pickBase()
  let finishDisable!: () => void
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<void>((resolve) => {
    finishDisable = resolve
  }))
  await act(() => button(changeModel)!.click())
  downloads = true
  await act(() => root.render(<Harness />))
  await act(() => {
    provider.activeFormat = null
    finishDisable()
  })
  expect(semantic.format).toBe('float32')
  expect(openSearch).not.toHaveBeenCalled()
  downloads = false
  await act(() => root.render(<Harness />))
  expect(baseRow().disabled).toBe(false)
  expect(baseRow().closest('details')!.open).toBe(false)
})

it('leaves focus on a control chosen while the model change was pending', async () => {
  await startWithBothModels()
  await pickBase()
  let fail!: (error: Error) => void
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<void>((_, reject) => {
    fail = reject
  }))
  await act(() => button(changeModel)!.click())
  const summary = baseRow().closest('details')!.querySelector('summary')!
  summary.focus()
  await act(() => fail(new Error('Unload failed')))
  expect(document.activeElement).toBe(summary)
})

it('keeps file actions separate from model selection and resets confirmation across rows', async () => {
  await startWithBothModels()
  downloads = true
  await act(() => root.render(<Harness />))
  expect(container.querySelector('select')).toBeNull()
  expect(fileRow().querySelector('button')).toBeNull()
  expect(fileRow('base-float32').querySelectorAll('button')).toHaveLength(1)
  await expandFiles('base-float32')
  await act(() => button('common.removeModel')!.click())
  expect(container.textContent).toContain('settings.searchModel.confirmRemove')
  expect(button('settings.searchModel.verify')).toBeUndefined()
  await expandFiles('dynamic-int8')
  expect(container.textContent).not.toContain('settings.searchModel.confirmRemove')
  expect(semantic.format).toBe('float32')
  expect(provider.activeFormat).toBe('float32')
  expect(openSearch).not.toHaveBeenCalled()
  expect(JSON.parse(localStorage.getItem('papercut.semantic-search.v1')!)).toEqual({
    enabled: true,
    format: 'float32',
  })
  expect(downloadCalls()).toHaveLength(0)
})

it.each([1, 2])('does not finish switching if preference write %i fails', async (failure) => {
  await startWithBothModels()
  await pickBase()
  const write = Storage.prototype.setItem
  let calls = 0
  const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(function (this: Storage, key, value) {
    if (++calls === failure) {
      throw new Error('Quota')
    }
    write.call(this, key, value)
  })
  try {
    await act(() => button(changeModel)!.click())
    expect(semantic.error).toContain('Unable to save')
    expect(provider.activeFormat).toBeNull()
    expect(semantic.format).toBe('float32')
    expect(calls).toBe(failure)
    expect(document.activeElement).toBe(baseRow())
  } finally {
    spy.mockRestore()
  }
})

it('drops a confirmed switch if the target files disappeared during unload', async () => {
  await startWithBothModels()
  await pickBase()
  baseCache.filesPresent = false
  baseCache.hasStoredFiles = false
  await act(() => button(changeModel)!.click())
  expect(semantic.enabled).toBe(false)
  expect(semantic.format).toBe('float32')
  expect(baseRow().textContent).toContain('common.download')
  expect(downloadCalls()).toHaveLength(0)
})

it('keeps a reported resident model until a fresh confirmation succeeds', async () => {
  await startWithBothModels()
  await pickBase()
  vi.mocked(invoke).mockResolvedValueOnce({ ...provider })
  await act(() => button(changeModel)!.click())
  expect(semantic.format).toBe('float32')
  expect(semantic.provider?.activeFormat).toBe('float32')
  await pickBase()
  await act(() => button(changeModel)!.click())
  expect(semantic.format).toBe('base-float32')
  expect(toggle().checked).toBe(false)
})

it('allows a downloaded choice while off without prompting or starting work', async () => {
  baseCache.filesPresent = true
  baseCache.hasStoredFiles = true
  await reopen()
  await pickBase()
  expect(container.querySelector('[role="dialog"]')).toBeNull()
  expect(semantic.format).toBe('base-float32')
  expect(toggle().checked).toBe(false)
  expect(vi.mocked(invoke).mock.calls.every(([command]) => command.endsWith('_status'))).toBe(true)
})

it.each(['success', 'failure', 'navigate'])('locks the switch and picker through final cache validation (%s)', async (outcome) => {
  await startWithBothModels()
  await pickBase()
  const normal = vi.mocked(invoke).getMockImplementation()!
  let release!: () => void
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === 'search_embedding_cache_status') {
      vi.mocked(invoke).mockImplementation(normal)
      await new Promise<void>((resolve) => {
        release = resolve
      })
      if (outcome === 'failure') {
        throw new Error('Final cache read failed')
      }
    }
    return normal(command, args, options)
  })
  await act(() => button(changeModel)!.click())
  expect(provider.activeFormat).toBeNull()
  expect(semantic.format).toBe('float32')
  expect(toggle().disabled).toBe(true)
  expect(baseRow().disabled).toBe(true)
  await enable()
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'search_embedding_configure')).toHaveLength(2)
  if (outcome === 'navigate') {
    downloads = true
    await act(() => root.render(<Harness />))
  }
  await act(() => release())
  if (outcome === 'failure') {
    expect(container.textContent).toContain('Final cache read failed')
    expect(document.activeElement).toBe(button('common.retry'))
    await act(() => button('common.retry')!.click())
  }
  expect(semantic.enabled).toBe(false)
  expect(semantic.format).toBe(outcome === 'success' ? 'base-float32' : 'float32')
  if (!downloads) {
    expect(toggle().disabled).toBe(false)
    expect(baseRow().disabled).toBe(false)
  }
})

it('rejects an idle cache poll made before disable finishes after a failed activation', async () => {
  vi.useFakeTimers()
  baseCache.filesPresent = baseCache.hasStoredFiles = true
  await enable()
  await act(() => rejectActivation(new Error('Activation failed')))
  await pickBase()
  let release!: () => void
  vi.mocked(invoke).mockImplementationOnce(() => new Promise<void>((resolve) => {
    release = resolve
  }))
  await act(() => button(changeModel)!.click())
  await act(() => vi.advanceTimersByTimeAsync(1000))
  baseCache.filesPresent = baseCache.hasStoredFiles = false
  await act(() => release())
  expect(baseRow().textContent).toContain('common.download')
  expect(semantic.format).toBe('float32')
  expect(JSON.parse(localStorage.getItem('papercut.semantic-search.v1')!)).toEqual({
    enabled: false,
    format: 'float32',
  })
})

it('guides recovery when enabled model files disappear and restores Download after explicit disable', async () => {
  await enable()
  smallCache.filesPresent = smallCache.hasStoredFiles = false
  await act(() => rejectActivation(new Error('Missing files')))
  const selected = () => container.querySelector<HTMLButtonElement>('.search-model-choice[value="float32"]')!
  expect(selected().textContent).toContain('settings.searchModel.missing')
  expect(selected().disabled).toBe(true)
  expect(container.textContent).toContain('settings.searchModel.turnOffToDownload')
  downloads = true
  await act(() => root.render(<Harness />))
  expect(fileRow().textContent).toContain('settings.searchModel.turnOffToDownload')
  expect(fileRow().querySelector('button')).toBeNull()
  await act(() => button('search.conceptual.openSettings')!.click())
  downloads = false
  await act(() => root.render(<Harness />))
  await act(() => toggle().click())
  expect(selected().textContent).toContain('common.download')
  await act(() => selected().click())
  expect(manage).toHaveBeenCalledWith('float32')
  downloads = true
  await act(() => root.render(<Harness />))
  expect(button('settings.searchModel.download')!.disabled).toBe(true)
  expect(downloadCalls()).toHaveLength(0)
})
