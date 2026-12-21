// @vitest-environment jsdom
import * as tauri from '@tauri-apps/api/core'
import {
  act,
  StrictMode,
  type ComponentProps,
} from 'react'
import { createRoot } from 'react-dom/client'
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import i18n from './i18n'
import App from './App'
import type { SearchOpenTarget } from './types/search'
import type { AppSettings } from './components/AppSettings/AppSettings'
import type { DocumentViewer } from './components/DocumentViewer/DocumentViewer'
import { HtmlViewer } from './viewers/HtmlViewer'
import * as translationWorkbench from './translation/components/TranslationPanel'
import * as translationApi from './translation/api/nativeTranslation'

vi.mock('@tauri-apps/api/core', { spy: true })
vi.mock('./document-export/pdfNavigation', () => ({ readPdfNavigation: async () => undefined }))

const scene = vi.hoisted(() => ({
  selectedDoc: null as string | null,
  realLibrary: false,
  showAudioNotice: true,
  docContent: '',
  searchOpenTarget: null as SearchOpenTarget | null,
  closeAudio: vi.fn(),
  clearDocument: vi.fn(),
  openDocument: vi.fn(),
  importBundle: vi.fn(),
  refreshSavedAudiobooks: vi.fn(),
  libraryImported: async () => {},
  move: vi.fn(),
  createFolder: vi.fn(),
  updateTitle: vi.fn(),
  importPaths: vi.fn(),
  drain: vi.fn(),
  notify: () => {},
  editTitle: (async () => {}) as (url: string, title: string) => Promise<void>,
  beforePartition: vi.fn(),
  dismiss: vi.fn(),
  rerun: vi.fn(),
}))
vi.mock('./hooks/usePagefind', () => ({
  usePagefind: () => ({
    allDocuments: [],
    documentsLoading: false,
  }),
}))
vi.mock('./hooks/useDocumentViewerState', () => ({
  useDocumentViewerState: () => ({
    selectedDoc: scene.selectedDoc,
    docContent: scene.docContent,
    searchOpenTarget: scene.searchOpenTarget,
    clearSelectedDocument: scene.clearDocument,
    openDocument: scene.openDocument,
    documentLoad: { status: 'idle' },
  }),
}))
vi.mock('./hooks/useTheme', () => ({ useTheme: () => ({ choice: 'light' }) }))
vi.mock('./hooks/useSearch', () => ({ useSearch: () => ({ rerunSearch: scene.rerun }) }))
vi.mock('./search-semantic/useSemanticSearch', () => ({ useSemanticSearch: () => ({ enabled: false }) }))
vi.mock('./search-semantic/useConceptualSearch', () => ({ useConceptualSearch: () => ({}) }))
vi.mock('./document-scanner/useDocumentScanner', () => ({
  useDocumentScanner: () => ({
    supported: false,
    photoImportSupported: false,
  }),
}))
vi.mock('./tts/playAnywhere/usePlayAnywhereReader', () => ({ usePlayAnywhereReader: () => ({}) }))
vi.mock('./tts/hooks/useAudiobookManager', () => ({
  useAudiobookManager: () => ({
    closeDocumentAudio: scene.closeAudio,
    importAudiobook: scene.importBundle,
    refreshSavedAudiobooks: scene.refreshSavedAudiobooks,
    audioControlsProps: { ttsState: { currentChunkIndex: null } },
    audiobooksPanelProps: { isSaving: false },
    audiobookNotice: scene.showAudioNotice ? {
      status: 'error',
      message: 'Invalid audiobook bundle',
    } : null,
    dismissAudiobookNotice: scene.dismiss,
    savedAudiobookDocumentUrls: new Set(),
  }),
}))
vi.mock('./components/AppHeader/AppHeader', () => ({
  AppHeader: ({ actions }: { actions: React.ReactNode }) => actions,
}))
vi.mock('./components/AppSettings/AppSettings', () => ({
  AppSettings: ({ onLibraryImported }: ComponentProps<typeof AppSettings>) => {
    scene.libraryImported = async () => { await onLibraryImported() }
    return null
  },
}))
vi.mock('./components/LibraryTab/LibraryTab', async (load) => {
  const { LibraryTab } = await load<typeof import('./components/LibraryTab/LibraryTab')>()
  return {
    LibraryTab: (props: ComponentProps<typeof LibraryTab>) => {
      scene.editTitle = props.onUpdateDocumentTitle
      return scene.realLibrary ? <LibraryTab {...props} /> : <div>Library surface</div>
    },
  }
})
vi.mock('./components/SearchTab/SearchTab', () => ({ SearchTab: () => <div>Search surface</div> }))
vi.mock('./components/AudiobooksTab/AudiobooksTab', () => ({ AudiobooksTab: () => <div>Audiobooks surface</div> }))
vi.mock('./components/DocumentViewer/DocumentViewer', () => ({
  DocumentViewer: ({ readerNotice, onExportPdf, appControls, headerControls, beforeDocument, content, url, onViewOriginal, onReturnToDraft }: ComponentProps<typeof DocumentViewer>) =>
    <div>Reader surface{onExportPdf && <button className="test-html" onClick={onExportPdf} />}{readerNotice}{appControls}{headerControls}{beforeDocument}<HtmlViewer url={url} content={content} />
      {onViewOriginal && <button onClick={() => onViewOriginal(undefined)}>View Original</button>}
      {onReturnToDraft && <button onClick={onReturnToDraft}>Return to Draft</button>}
    </div>,
}))
vi.mock('./tts/components/AudioControls', () => ({ AudioControls: () => null }))

afterEach(() => {
  scene.docContent = ''
  scene.searchOpenTarget = null
  scene.realLibrary = false
  scene.showAudioNotice = true
  vi.restoreAllMocks()
  vi.clearAllMocks()
  vi.unstubAllGlobals()
  localStorage.clear()
  document.body.replaceChildren()
})

it.each(['library', 'search', 'audiobooks', 'reader'])('shows one dismissible import failure on the %s surface', async surface => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  scene.selectedDoc = surface === 'reader' ? '/documents/book.html' : null
  const host = document.createElement('div')
  document.body.append(host)
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    if (surface === 'search' || surface === 'audiobooks') {
      const label = i18n.t(`navigation.${surface}` as const)
      const tab = Array.from(host.querySelectorAll<HTMLButtonElement>('[role="tab"]'))
        .find(button => button.textContent?.includes(label))!
      await act(async () => tab.click())
    }
    expect(host.textContent).toContain(surface[0].toUpperCase() + surface.slice(1) + ' surface')
    expect(host.querySelectorAll('[role="alert"]')).toHaveLength(1)
    expect(host.querySelector('[role="alert"]')!.textContent).toContain('Invalid audiobook bundle')
    await act(async () => host.querySelector<HTMLButtonElement>('.app-action-toast-dismiss')!.click())
    expect(scene.dismiss).toHaveBeenCalledOnce()
  } finally {
    await act(async () => root.unmount())
  }
})

it('refreshes the saved translations in place after a Library transfer import', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  scene.selectedDoc = null
  const listDrafts = vi.spyOn(translationApi, 'listTranslatedDocuments').mockResolvedValue([])
  vi.spyOn(translationApi, 'listTranslationCheckpoints').mockResolvedValue([])
  vi.spyOn(translationApi, 'getTranslationCapabilities').mockResolvedValue({
    available: true,
    platform: 'linux',
    backend: 'test',
    reason: '',
    defaultQualityMode: 'balanced',
    models: [],
  })
  vi.spyOn(translationApi, 'listenTranslationProgress').mockResolvedValue(() => {})
  vi.spyOn(translationApi, 'listenTranslationModelInstallProgress').mockResolvedValue(() => {})

  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    const translate = [...host.querySelectorAll<HTMLButtonElement>('[role="tab"]')]
      .find(button => button.textContent?.includes(i18n.t('navigation.translation')))!
    await act(async () => translate.click())
    expect(host.querySelector('.translation-document-item')).toBeNull()

    listDrafts.mockResolvedValue([{
      id: 'transferred-draft',
      title: 'Imported English Draft',
      documentUrl: '/uploads/draft.html',
      sourceDocumentUrl: '/uploads/original.html',
      sourceLanguage: 'es',
      targetLanguage: 'en',
      modelId: 'hy-mt3-7b-q4-k-m',
      status: 'stored',
      createdAtMs: 1,
      updatedAtMs: 1,
    }])
    await act(async () => scene.libraryImported())
    expect(translate.getAttribute('aria-selected')).toBe('true')
    expect(host.querySelector('.translation-document-item .media-item-title')?.textContent)
      .toBe('Imported English Draft')
    expect(scene.refreshSavedAudiobooks).toHaveBeenCalledExactlyOnceWith({ throwOnError: true })
    listDrafts.mockRejectedValueOnce(new Error('Could not list drafts'))
    await act(async () => {
      await expect(scene.libraryImported()).rejects.toThrow('Library refresh after transfer failed')
    })
    scene.refreshSavedAudiobooks.mockRejectedValueOnce(new Error('Could not list audiobooks'))
    await act(async () => {
      await expect(scene.libraryImported()).rejects.toThrow('Library refresh after transfer failed')
    })
  } finally {
    await act(async () => root.unmount())
  }
})

it('uses the shared toast for export and delete and keeps each dismissal across tabs', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('CSS', { escape: (value: string) => value })
  scene.selectedDoc = null
  scene.showAudioNotice = false
  const draft = {
    id: 'shared-toast-draft', title: 'Synthetic draft', documentUrl: '/uploads/draft.html',
    sourceDocumentUrl: '/uploads/original.html', sourceLanguage: 'es', targetLanguage: 'en',
    modelId: 'hy-mt3-7b-q4-k-m', status: 'stored', createdAtMs: 1, updatedAtMs: 1,
  }
  let documents = [draft]
  vi.spyOn(translationApi, 'listTranslatedDocuments').mockImplementation(async () => documents)
  vi.spyOn(translationApi, 'listTranslationCheckpoints').mockResolvedValue([])
  vi.spyOn(translationApi, 'getTranslationCapabilities').mockResolvedValue({
    available: true, platform: 'linux', backend: 'test', reason: '', defaultQualityMode: 'balanced', models: [],
  })
  vi.spyOn(translationApi, 'listenTranslationProgress').mockResolvedValue(() => {})
  vi.spyOn(translationApi, 'listenTranslationModelInstallProgress').mockResolvedValue(() => {})
  let finishExport!: (saved: boolean) => void
  vi.spyOn(translationApi, 'exportTranslationPair').mockReturnValue(new Promise(resolve => { finishExport = resolve }))
  vi.spyOn(translationApi, 'deleteTranslatedDocument').mockImplementation(async id => {
    documents = []
    return { id, deleted: true, bytesFreed: 10, message: 'Deleted' }
  })
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const toast = () => host.querySelector('.app-action-toast')
  async function tab(label: string) {
    const node = [...host.querySelectorAll<HTMLButtonElement>('[role="tab"]')].find(button => button.textContent?.includes(label))!
    await act(async () => node.click())
  }
  async function action(label: string) {
    const trigger = host.querySelector<HTMLButtonElement>('.saved-item-actions-trigger')!
    await act(async () => {
      trigger.focus()
      trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))
    })
    const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(node => node.textContent?.startsWith(label))!
    await act(async () => item.click())
  }
  async function dismiss() {
    await act(async () => toast()?.querySelector<HTMLButtonElement>('button')?.click())
    expect(toast()).toBeNull()
    await tab(i18n.t('navigation.library'))
    await tab(i18n.t('navigation.translation'))
    expect(toast()).toBeNull()
  }

  try {
    await act(async () => root.render(<App />))
    await tab(i18n.t('navigation.translation'))
    await action(i18n.t('translation.documents.exportPair'))
    await tab(i18n.t('navigation.audiobooks'))
    await act(async () => finishExport(true))
    expect(toast()?.textContent).toContain(i18n.t('translation.documents.exportSaved', { title: draft.title }))
    expect(toast()?.getAttribute('role')).toBe('status')
    await dismiss()
    expect(host.querySelector('.translation-document-item')).not.toBeNull()

    await action(i18n.t('common.delete'))
    await act(async () => host.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(toast()?.textContent).toContain(i18n.t('translation.status.documentDeleted'))
    expect(host.querySelector('.translation-document-item')).toBeNull()
    await dismiss()
  } finally {
    await act(async () => root.unmount())
  }
})

const book = {
  id: 'aa',
  title: 'Saved book',
  url: '/uploads/aa.html',
  format: 'epub',
  sourceKind: 'html',
  sections: [],
}
const recognizedPdf = {
  ...book,
  url: '/uploads/aa.pdf',
  format: 'pdf',
  sourceKind: 'pdf',
  textStatus: 'ready',
}

it('exports independently of OCR and shows a dismissible app toast after exporting', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('CSS', { escape: (value: string) => value })
  scene.selectedDoc = recognizedPdf.url
  scene.realLibrary = true
  scene.showAudioNotice = false
  vi.mocked(tauri.invoke).mockResolvedValueOnce(true).mockResolvedValueOnce(true)
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  try {
    await act(async () => root.render(<App />))
    await act(async () => document.querySelector<HTMLButtonElement>('.test-html')!.click())
    expect(document.querySelector('.pdf-recognition-popover')).toBeNull()
    expect(document.querySelector('.app-dialog')?.textContent).toContain(i18n.t('reader.pdf.readingCopyExportDescription'))
    await act(async () => document.querySelector<HTMLButtonElement>('.pdf-recognition-prompt-export')!.click())
    expect(document.querySelector('.pdf-recognition-popover')).toBeNull()
    const toast = document.querySelector('.app-action-toast')
    expect(toast?.getAttribute('role')).toBe('status')
    expect(toast?.textContent).toContain(i18n.t('reader.pdf.readingCopyExported'))
    await act(async () => toast?.querySelector<HTMLButtonElement>('button')!.click())
    expect(document.querySelector('.app-action-toast')).toBeNull()
  } finally {
    await act(async () => root.unmount())
  }
})

it('submits from the reader and leaves only when the user opens View Progress', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  scene.realLibrary = true
  scene.selectedDoc = book.url
  scene.docContent = '<html lang="fr-CA"><body><p>Un livre.</p></body></html>'
  scene.drain.mockResolvedValue([])
  scene.clearDocument.mockImplementationOnce(() => { scene.selectedDoc = null })
  vi.spyOn(translationApi, 'getTranslatedDocumentInfo').mockResolvedValue(null)
  vi.spyOn(translationApi, 'listTranslatedDocuments').mockResolvedValue([])
  vi.spyOn(translationApi, 'listTranslationCheckpoints').mockResolvedValue([])
  vi.spyOn(translationApi, 'listenTranslationModelInstallProgress').mockResolvedValue(() => {})
  vi.spyOn(translationApi, 'listenTranslationProgress').mockResolvedValue(() => {})
  vi.spyOn(translationApi, 'getTranslationHardware').mockResolvedValue({ gpuName: null, supportsTwoPassages: false })
  const modelId = 'hy-mt3-7b-q4-k-m'
  vi.spyOn(translationApi, 'getTranslationCapabilities').mockResolvedValue({
    available: true, backend: 'test', reason: '', platform: 'linux', defaultQualityMode: 'balanced',
    models: [{
      id: modelId, name: 'Hy-MT3', engine: 'llama.cpp', available: true, tier: 'quality',
      manifestState: 'pinned-file-manifest', sourceLanguages: ['es', 'fr'], targetLanguages: ['en'],
      defaultQualityMode: 'balanced', recommendedPlatforms: ['desktop'], licenseNotes: '', sizeNotes: '', notes: '',
    }],
  })
  vi.spyOn(translationApi, 'getTranslationModelStatus').mockResolvedValue({
    modelId, installed: true, installing: false, archiveBytes: 0, installedBytes: 0, sha256: '', sourceUrl: '', sourceLabel: '', message: '',
  })
  const start = vi.spyOn(translationApi, 'startTranslationJob').mockReturnValue(new Promise(() => {}))
  const panel = vi.spyOn(translationWorkbench, 'TranslationPanel').mockReturnValue(<div />)
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  const button = (label: string) => Array.from(document.querySelectorAll('button')).find(node => node.textContent?.trim() === label)!
  try {
    await act(async () => root.render(<App />))
    const article = document.querySelector('article.document-html-surface')
    expect(article).not.toBeNull()
    const translate = document.querySelector<HTMLButtonElement>('.reader-translate-btn')!
    expect(translate.getAttribute('aria-haspopup')).toBe('dialog')
    await act(async () => translate.click())
    expect(document.querySelector<HTMLSelectElement>('[role="dialog"] select')?.value).toBe('fr')
    await act(async () => button(i18n.t('common.cancel')).click())
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(document.querySelector('article.document-html-surface')).toBe(article)
    expect(start).not.toHaveBeenCalled()

    await act(async () => translate.click())
    await act(async () => button(i18n.t('translation.request.start')).click())
    expect(start).toHaveBeenCalledOnce()
    expect(start).toHaveBeenCalledWith(expect.objectContaining({
      documentUrl: book.url, sourceLanguage: 'fr', targetLanguage: 'en', modelId,
    }))
    expect(document.querySelector('article.document-html-surface')).toBe(article)
    expect(scene.clearDocument).not.toHaveBeenCalled()
    expect(scene.closeAudio).not.toHaveBeenCalled()
    expect(panel).not.toHaveBeenCalled()
    expect(document.querySelector('.reader-translation-progress')).toBeNull()
    expect(document.querySelector('.reader-translate-btn')).toBe(translate)
    expect(translate.querySelector('.spinner')).not.toBeNull()
    expect(translate.hasAttribute('aria-haspopup')).toBe(false)
    await act(async () => translate.click())
    expect(scene.clearDocument).toHaveBeenCalledWith({ restoreBrowseScroll: false })
    expect(panel.mock.lastCall?.[0].startState).toMatchObject({ checking: true, documentTitle: book.title })
  } finally {
    await act(async () => root.unmount())
  }
})

it.each([true, false])('offers translation after checking whether the uploaded reader is a draft (%s)', async isDraft => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  scene.realLibrary = true
  scene.selectedDoc = book.url
  scene.drain.mockResolvedValue([])
  let finish!: (doc: translationApi.TranslatedDocumentInfo | null) => void
  vi.spyOn(translationApi, 'getTranslatedDocumentInfo').mockReturnValue(new Promise(resolve => { finish = resolve }))
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    expect(host.querySelector('.reader-translate-btn')).toBeNull()
    await act(async () => finish(isDraft ? {
      id: book.id,
      title: book.title,
      documentUrl: book.url,
      sourceDocumentUrl: '/uploads/missing.html',
      sourceLanguage: 'fr',
      targetLanguage: 'en',
      modelId: 'legacy',
      status: 'ready',
      createdAtMs: 1,
      updatedAtMs: 1,
    } : null))
    expect(Boolean(host.querySelector('.reader-translate-btn'))).toBe(!isDraft)
  } finally {
    await act(async () => root.unmount())
  }
})

it.each([
  {
    viewingDraft: true,
    sourceAvailable: true,
    retainedOriginals: 0,
    translatedPassages: 3,
  },
  {
    viewingDraft: true,
    sourceAvailable: false,
    retainedOriginals: 2,
    translatedPassages: 3,
  },
  {
    viewingDraft: true,
    sourceAvailable: true,
    retainedOriginals: 2,
    translatedPassages: null,
  },
  {
    viewingDraft: false,
    sourceAvailable: true,
    retainedOriginals: 0,
    translatedPassages: 3,
  },
])('explains machine translation in the saved reader with %o', async ({ viewingDraft, sourceAvailable, retainedOriginals, translatedPassages }) => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  scene.realLibrary = sourceAvailable
  scene.drain.mockResolvedValue([])
  const documentUrl = '/uploads/draft.html'
  scene.selectedDoc = viewingDraft ? documentUrl : book.url
  vi.spyOn(translationApi, 'getTranslatedDocumentInfo').mockResolvedValue(viewingDraft ? {
    id: 'draft',
    documentUrl,
    sourceDocumentUrl: book.url,
    retainedOriginals,
    translatedPassages,
    title: 'Draft',
    sourceLanguage: 'es',
    targetLanguage: 'en',
    modelId: 'hy-mt3-7b-q4-k-m',
    status: 'complete',
    createdAtMs: 1,
    updatedAtMs: 1,
  } : null)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    const notice = host.querySelector('.translation-reader-notice')
    expect(Boolean(notice)).toBe(viewingDraft)
    if (viewingDraft) {
      expect(notice?.querySelector('p > strong')?.textContent).toBe('Note')
      expect(notice?.querySelector('p')?.textContent).toBe(
        'Note — Machine translations can get who did what wrong or change the meaning of sentences.' +
        ' The passage count shows how much of the document has a draft. A complete draft can still contain untranslated words.' +
        (sourceAvailable ? ' If any passages seem unclear, choose “View Original” to compare them with the source text.' : ''),
      )
      expect(notice?.textContent).toContain('Model: Hy-MT3 7B')
      expect(notice?.textContent).toContain('Quantization: Q4_K_M')
      expect(notice?.textContent?.includes('Passages Translated:')).toBe(translatedPassages != null)
      if (translatedPassages != null) expect(notice?.textContent).toContain(`Passages Translated: 3 of ${3 + retainedOriginals}`)
      if (retainedOriginals) {
        expect(notice?.textContent).toContain('2')
      }
    }
  } finally {
    await act(async () => root.unmount())
  }
})

it('returns to the draft viewport even when View Original has no matching passage', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  vi.stubGlobal('scrollY', 820)
  scene.realLibrary = true
  scene.drain.mockResolvedValue([])
  const documentUrl = '/uploads/draft.html'
  scene.selectedDoc = documentUrl
  vi.spyOn(translationApi, 'getTranslatedDocumentInfo').mockImplementation(async url => url === documentUrl ? {
    id: 'draft',
    documentUrl,
    sourceDocumentUrl: book.url,
    title: 'Draft',
    sourceLanguage: 'es',
    targetLanguage: 'en',
    modelId: 'hy-mt3-7b-q4-k-m',
    status: 'complete',
    createdAtMs: 1,
    updatedAtMs: 1,
  } : null)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const click = (label: string) => act(async () => {
    Array.from(host.querySelectorAll('button')).find(button => button.textContent === label)!.click()
  })
  try {
    await act(async () => root.render(<App />))
    await click('View Original')
    expect(scene.openDocument.mock.calls[0]?.slice(0, 2)).toEqual([book.url, {
      readerPassagePath: undefined,
      returnDraft: {
        url: documentUrl,
        scrollY: 820,
      },
    }])
    scene.selectedDoc = book.url
    scene.searchOpenTarget = scene.openDocument.mock.calls[0][1]
    vi.stubGlobal('scrollY', 310)
    await act(async () => root.render(<App />))
    await click('Return to Draft')
    expect(scene.openDocument.mock.calls[1]?.slice(0, 2)).toEqual([documentUrl, { readerScrollY: 820 }])
  } finally {
    await act(async () => root.unmount())
  }
})

const shelf = {
  folders: [{
    id: 'shelf',
    name: 'Shelf',
    depth: 0,
    sortOrder: 0,
    createdAtMs: 0,
    updatedAtMs: 0,
  }],
  documentLocations: [],
}
const emptyImport = {
  selected: 1,
  imported: [] as (typeof book)[],
  failures: [],
  cancelled: false,
}

vi.mock('./uploads/DocumentUploads', async (load) => ({
  ...await load<typeof import('./uploads/DocumentUploads')>(),
  listUploadedDocuments: async () => {
    if (!scene.realLibrary) return []
    return [scene.selectedDoc === recognizedPdf.url ? recognizedPdf : book]
  },
  getUploadedLibraryOrganization: async () => shelf,
  moveUploadedLibraryItems: scene.move,
  createUploadedLibraryFolder: scene.createFolder,
  updateUploadedDocumentTitle: scene.updateTitle,
  importDocumentPaths: scene.importPaths,
  listenDocumentBatchProgress: async () => () => {},
  listenOpenDocumentRequests: async (notify: () => void) => {
    scene.notify = notify
    return () => {}
  },
  takeOpenDocumentSources: scene.drain,
}))

vi.mock('./tts/api/nativeTts', async (load) => ({
  ...await load<typeof import('./tts/api/nativeTts')>(),
  partitionOpenDocumentSources: async (sources: string[]) => {
    scene.beforePartition()
    return {
      documents: sources.filter(source => source.endsWith('.epub')),
      bundles: sources.filter(source => source.endsWith('.bundle')),
    }
  },
}))

describe('Library operation admission', () => {
  function deferred<T>() {
    let resolve!: (value: T) => void
    const promise = new Promise<T>(done => {
      resolve = done
    })
    return {
      promise,
      resolve,
    }
  }

  let host: HTMLDivElement
  let root: ReturnType<typeof createRoot>
  beforeEach(async () => {
    scene.realLibrary = true
    scene.selectedDoc = null
    vi.resetAllMocks()
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Android')
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    vi.stubGlobal('__TAURI_INTERNALS__', {})
    vi.stubGlobal('CSS', { escape: (value: string) => value.replace(/[^a-zA-Z0-9_-]/g, c => '\\\\' + c) })
    scene.move.mockResolvedValue(shelf)
    scene.createFolder.mockResolvedValue(shelf.folders[0])
    scene.updateTitle.mockResolvedValue(book)
    scene.drain.mockResolvedValue([])
    scene.importPaths.mockResolvedValue(emptyImport)
    scene.importBundle.mockResolvedValue(undefined)
    localStorage.setItem('papercut.library-view.v1', 'gallery')
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    await act(async () => root.render(<StrictMode><App /></StrictMode>))
  })

  afterEach(async () => {
    await act(async () => root.unmount())
    host.remove()
  })

  function button(selector: string) {
    const result = host.querySelector<HTMLButtonElement>(selector)
    expect(result, selector).not.toBeNull()
    return result!
  }

  async function click(selector: string) {
    const element = button(selector)
    expect(element.disabled, selector).toBe(false)
    await act(async () => element.click())
  }

  async function prepareMove() {
    await click('.document-manage-btn')
    await click('[aria-label="Select Saved book"]')
    await click('.uploaded-library-task-actions button')
    await click('.uploaded-library-destination')
    await click('.app-dialog-submit')
    expect(host.querySelector('[role="dialog"] h2')?.textContent).toBe('Move these documents to this folder?')
  }

  async function deliver(...paths: string[]) {
    scene.drain.mockResolvedValueOnce(paths)
    await act(async () => scene.notify())
  }

  it.each(['move', 'title'] as const)('retains Open With documents while a %s holds admission', async holder => {
    const held = deferred<typeof shelf>()
    const edited = deferred<typeof book>()
    let titleRun: Promise<void> | undefined
    if (holder === 'move') {
      scene.move.mockReturnValueOnce(held.promise)
      await prepareMove()
      await click('.app-dialog-submit')
      expect(scene.move).toHaveBeenCalledExactlyOnceWith(['aa'], [], 'shelf')
    } else {
      scene.updateTitle.mockReturnValueOnce(edited.promise)
      await act(async () => {
        titleRun = scene.editTitle(book.url, book.title)
      })
      expect(scene.updateTitle).toHaveBeenCalledExactlyOnceWith(book.url, book.title)
    }
    await deliver('overlap.epub', 'companion.bundle')
    expect.soft(scene.importPaths).not.toHaveBeenCalled()
    expect.soft(scene.importBundle).not.toHaveBeenCalled()
    expect.soft(scene.clearDocument).not.toHaveBeenCalled()
    await act(async () => {
      held.resolve(shelf)
      edited.resolve(book)
      await titleRun
    })
    expect.soft(scene.importPaths).toHaveBeenCalledExactlyOnceWith(['overlap.epub'])
    expect(scene.importBundle.mock.calls.map(([, source]) => source)).toEqual(['companion.bundle'])
  })

  it('waits for a Library write that starts while a bundle is being classified', async () => {
    const edited = deferred<typeof book>()
    scene.updateTitle.mockReturnValueOnce(edited.promise)
    let titleRun: Promise<void> | undefined
    scene.beforePartition.mockImplementationOnce(() => {
      titleRun = scene.editTitle(book.url, book.title)
    })
    await deliver('pending.bundle')
    expect(scene.updateTitle).toHaveBeenCalledOnce()
    expect.soft(scene.importBundle).not.toHaveBeenCalled()

    await act(async () => {
      edited.resolve(book)
      await titleRun
    })
    expect(scene.importBundle).toHaveBeenCalledExactlyOnceWith(expect.any(Function), 'pending.bundle')
  })

  it('does not retry an admitted file import that failed', async () => {
    scene.importPaths.mockRejectedValueOnce(new Error('Import failed'))
    await deliver('broken.epub', 'companion.bundle')

    expect(scene.importPaths).toHaveBeenCalledExactlyOnceWith(['broken.epub'])
    expect(scene.importBundle).toHaveBeenCalledExactlyOnceWith(expect.any(Function), 'companion.bundle')
    expect(host.textContent).toContain('Import failed')

    await deliver('next.epub')
    expect(scene.importPaths.mock.calls).toEqual([[['broken.epub']], [['next.epub']]])
  })

  it('keeps an open move confirmation through a successful Open With import', async () => {
    await prepareMove()
    const imported = deferred<typeof emptyImport>()
    scene.importPaths.mockReturnValueOnce(imported.promise)
    scene.importBundle.mockImplementationOnce(async (open?: (url: string) => Promise<void>) => open?.(book.url))
    await deliver('opened.epub', 'companion.bundle')
    expect(scene.importPaths).toHaveBeenCalledExactlyOnceWith(['opened.epub'])
    expect.soft(host.querySelector('[role="dialog"] h2')?.textContent).toBe('Move these documents to this folder?')
    expect.soft(host.querySelector('.uploaded-library-selection-count')?.textContent).toBe('1 document selected')
    const confirmation = host.querySelector('[role="dialog"]')
    expect.soft(confirmation?.querySelector<HTMLButtonElement>('.app-dialog-submit')?.disabled).toBe(true)
    expect.soft(confirmation?.querySelector('[role="alert"]')?.textContent).toBe('Another Library operation is already in progress.')

    await act(async () => imported.resolve({
      ...emptyImport,
      imported: [book],
    }))
    expect(scene.importBundle).toHaveBeenCalledExactlyOnceWith(undefined, 'companion.bundle')
    expect.soft(scene.openDocument).not.toHaveBeenCalled()
    expect(host.querySelector('[role="dialog"] h2')?.textContent).toBe('Move these documents to this folder?')
    expect(host.querySelector('[role="dialog"] [role="alert"]')).toBeNull()
    expect(host.querySelector<HTMLButtonElement>('[role="dialog"] .app-dialog-submit')?.disabled).toBe(false)
    await click('.app-dialog-submit')
    expect(scene.move).toHaveBeenCalledExactlyOnceWith(['aa'], [], 'shelf')
  })

  it('clears the folder dialog busy message and submits the original name after an Open With import', async () => {
    await click('.document-manage-btn')
    await click('.uploaded-library-icon-action')
    const input = host.querySelector<HTMLInputElement>('[role="dialog"] input')!
    const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
    await act(() => {
      setValue.call(input, 'My folder')
      input.dispatchEvent(new Event('input', { bubbles: true }))
    })

    const imported = deferred<typeof emptyImport>()
    scene.importPaths.mockReturnValueOnce(imported.promise)
    await deliver('opened.epub')
    await click('.app-dialog-submit')
    expect(input.value).toBe('My folder')
    expect.soft(host.querySelector('.text-input-dialog-error')?.textContent).toBe('Another Library operation is already in progress.')
    expect(scene.createFolder).not.toHaveBeenCalled()

    await act(async () => imported.resolve(emptyImport))
    expect(input.value).toBe('My folder')
    expect.soft(host.querySelector('.text-input-dialog-error')).toBeNull()
    await click('.app-dialog-submit')
    expect(scene.createFolder).toHaveBeenCalledExactlyOnceWith(null, 'My folder')
    expect(host.querySelector('[role="dialog"]')).toBeNull()
  })

  it('clears the move dialog busy message after a title write without losing the selection', async () => {
    await prepareMove()
    const held = deferred<typeof book>()
    scene.updateTitle.mockReturnValueOnce(held.promise)
    let titleRun!: Promise<void>
    await act(async () => {
      titleRun = scene.editTitle(book.url, book.title)
    })

    const dialog = host.querySelector('[role="dialog"]')
    expect.soft(button('.app-dialog-submit').disabled).toBe(true)
    expect.soft(dialog?.querySelector('[role="alert"]')?.textContent).toBe('Another Library operation is already in progress.')
    expect.soft(host.querySelector('.uploaded-library-selection-count')?.textContent).toBe('1 document selected')
    expect.soft(scene.move).not.toHaveBeenCalled()

    await act(async () => {
      held.resolve(book)
      await titleRun
    })
    expect(host.querySelector('[role="dialog"]')).toBe(dialog)
    expect(dialog?.querySelector('[role="alert"]')).toBeNull()
    await click('.app-dialog-submit')
    expect(scene.move).toHaveBeenCalledExactlyOnceWith(['aa'], [], 'shelf')
    expect(host.querySelector('[role="dialog"]')).toBeNull()
  })

  it('ignores an admission rejection that settles after the blocking write', async () => {
    await prepareMove()
    const held = deferred<typeof book>()
    scene.updateTitle.mockReturnValueOnce(held.promise)
    const submit = button('.app-dialog-submit')
    await act(async () => {
      const titleRun = scene.editTitle(book.url, book.title)
      // Submit before React commits the busy state, then release the title write.
      submit.click()
      held.resolve(book)
      await titleRun
    })

    expect(scene.move).not.toHaveBeenCalled()
    expect(host.querySelector('[role="dialog"] [role="alert"]')).toBeNull()
    await click('.app-dialog-submit')
    expect(scene.move).toHaveBeenCalledExactlyOnceWith(['aa'], [], 'shelf')
  })
})
