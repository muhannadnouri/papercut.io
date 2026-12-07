// @vitest-environment jsdom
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
import type { DocumentViewer } from './components/DocumentViewer/DocumentViewer'
import { HtmlViewer } from './viewers/HtmlViewer'
import * as translationWorkbench from './translation/components/TranslationPanel'
import * as translationApi from './translation/api/nativeTranslation'

const scene = vi.hoisted(() => ({
  selectedDoc: null as string | null,
  realLibrary: false,
  docContent: '',
  closeAudio: vi.fn(),
  clearDocument: vi.fn(),
  openDocument: vi.fn(),
  importBundle: vi.fn(),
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
    audioControlsProps: { ttsState: { currentChunkIndex: null } },
    audiobooksPanelProps: { isSaving: false },
    audiobookNotice: {
      status: 'error',
      message: 'Invalid audiobook bundle',
    },
    dismissAudiobookNotice: scene.dismiss,
    savedAudiobookDocumentUrls: new Set(),
  }),
}))
vi.mock('./components/AppHeader/AppHeader', () => ({ AppHeader: () => null }))
vi.mock('./components/AppSettings/AppSettings', () => ({ AppSettings: () => null }))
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
  DocumentViewer: ({ readerNotice, headerControls, content, url }: ComponentProps<typeof DocumentViewer>) =>
    <div>Reader surface{readerNotice}{headerControls}<HtmlViewer url={url} content={content} /></div>,
}))
vi.mock('./tts/components/AudioControls', () => ({
  AudioControls: ({ onRequestTranslation }: { onRequestTranslation?: () => void }) =>
    onRequestTranslation && <button onClick={onRequestTranslation}>Translate reader</button>,
}))

afterEach(() => {
  scene.docContent = ''
  scene.realLibrary = false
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
    await act(async () => host.querySelector<HTMLButtonElement>('.audiobook-action-toast-dismiss')!.click())
    expect(scene.dismiss).toHaveBeenCalledOnce()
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
it('carries the stored EPUB reader language into the translation workbench', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  scene.realLibrary = true
  scene.selectedDoc = book.url
  scene.docContent = '<html lang="fr-CA"><body><p>Un livre.</p></body></html>'
  scene.drain.mockResolvedValue([])
  scene.clearDocument.mockImplementationOnce(() => {
    scene.selectedDoc = null
  })
  vi.spyOn(translationApi, 'listTranslatedDocuments').mockResolvedValue([])
  const panel = vi.spyOn(translationWorkbench, 'TranslationPanel').mockReturnValue(<div />)
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  try {
    await act(async () => root.render(<App />))
    const translate = Array.from(document.querySelectorAll('button')).find(button => button.textContent === 'Translate reader')!
    await act(async () => translate.click())
    expect(panel.mock.lastCall?.[0].selectedDocument).toMatchObject({
      url: book.url,
      language: 'fr-CA',
    })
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
  let finish!: (docs: translationApi.TranslatedDocumentInfo[]) => void
  vi.spyOn(translationApi, 'listTranslatedDocuments').mockReturnValue(new Promise(resolve => { finish = resolve }))
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    expect(host.textContent).not.toContain('Translate reader')
    await act(async () => finish(isDraft ? [{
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
    }] : []))
    expect(host.textContent?.includes('Translate reader')).toBe(!isDraft)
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
  vi.spyOn(translationApi, 'listTranslatedDocuments').mockResolvedValue([{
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
  }])
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  try {
    await act(async () => root.render(<App />))
    const notice = host.querySelector('.translation-reader-notice')
    expect(Boolean(notice)).toBe(viewingDraft)
    if (viewingDraft) {
      expect(notice?.textContent).toContain('This machine translation may attribute an action to the wrong person or change the meaning of a sentence.')
      expect(notice?.textContent).toContain('Model: Hy-MT3 7B')
      expect(notice?.textContent).toContain('Quantization: Q4_K_M')
      expect(notice?.textContent?.includes('View Original')).toBe(sourceAvailable)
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
  listUploadedDocuments: async () => scene.realLibrary ? [book] : [],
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
