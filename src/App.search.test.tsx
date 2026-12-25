// @vitest-environment jsdom
import {
  act,
  StrictMode,
  useLayoutEffect,
  type ComponentProps,
} from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import App from './App'
import './i18n'
import { parseSearchQuery } from './utils/phraseSearch'
import type { SearchTab } from './components/SearchTab/SearchTab'
import type { DocumentViewer } from './components/DocumentViewer/DocumentViewer'
import type { ConceptualResponse } from './search-semantic/useConceptualSearch'
import type {
  UploadedDocument,
  UploadedDocumentSearchResponse,
} from './uploads/DocumentUploads'

const providers = vi.hoisted(() => ({
  keyword: vi.fn(),
  conceptual: vi.fn(),
}))

const documents = ['Guide', 'Archive', 'Depot', 'Annex'].map((title): UploadedDocument => ({
  id: title.toLowerCase(),
  url: '/uploads/' + title.toLowerCase() + '.html',
  title,
  format: 'html',
  sourceKind: 'html',
  importedAtMs: 1,
  bytes: 100,
  sections: 1,
  textStatus: 'ready',
}))
const [guide, archive, depot, annex] = documents

vi.mock('@tauri-apps/api/core', async load => ({
  ...await load<typeof import('@tauri-apps/api/core')>(),
  isTauri: () => true,
  invoke: (command: string, request?: unknown) => command === 'myna_ocr_status'
    ? Promise.resolve(undefined)
    : providers.conceptual(command, request),
}))
vi.mock('./utils/phraseSearch', async load => {
  const actual = await load<typeof import('./utils/phraseSearch')>()
  return {
    ...actual,
    parseSearchQuery: vi.fn(actual.parseSearchQuery),
  }
})
vi.mock('./uploads/DocumentUploads', async load => ({
  ...await load<typeof import('./uploads/DocumentUploads')>(),
  searchUploadedDocuments: providers.keyword,
  getUploadedReaderDocument: async () => ({
    html: '<p>Source text</p>',
    outline: [],
  }),
}))
vi.mock('./hooks/usePagefind', () => {
  const pagefind = {
    pagefindRef: { current: null },
    allDocuments: [],
    documentsLoading: false,
  }
  return { usePagefind: () => pagefind }
})
vi.mock('./hooks/useUploadedLibrary', () => ({
  useUploadedLibrary: () => ({
    uploadedDocuments: documents,
    documentImport: { status: 'idle' },
  }),
}))
vi.mock('./hooks/useTheme', () => ({ useTheme: () => ({ choice: 'light' }) }))
vi.mock('./search-semantic/useSemanticSearch', () => {
  const semantic = {
    enabled: true,
    format: 'float32',
    busy: false,
    provider: {
      compiled: true,
      activeFormat: 'float32',
    },
  }
  return { useSemanticSearch: () => semantic }
})
vi.mock('./document-scanner/useDocumentScanner', () => ({ useDocumentScanner: () => ({ supported: false }) }))
vi.mock('./tts/playAnywhere/usePlayAnywhereReader', () => ({ usePlayAnywhereReader: () => ({}) }))
vi.mock('./tts/hooks/useAudiobookManager', () => ({
  useAudiobookManager: () => ({
    audioControlsProps: { ttsState: { currentChunkIndex: null } },
    audiobooksPanelProps: { isSaving: false },
    closeDocumentAudio: vi.fn(),
    savedAudiobookDocumentUrls: new Set(),
  }),
}))
vi.mock('./components/AppSettings/AppSettings', () => ({ AppSettings: () => null }))
vi.mock('./components/LibraryTab/LibraryTab', () => ({ LibraryTab: () => null }))
vi.mock('./components/DocumentViewer/DocumentViewer', () => ({
  DocumentViewer: ({ url, searchTarget, onClose }: ComponentProps<typeof DocumentViewer>) => <section aria-label="Reader">
    <p>{url}</p>
    <p>{searchTarget?.text}</p>
    <button type="button" onClick={onClose}>Back</button>
  </section>,
}))

// Exercise App's actual composition and observe the state supplied to the result views.
let search: ComponentProps<typeof SearchTab>
const searchRenders: ComponentProps<typeof SearchTab>[] = []
let mountSearchTab = false
vi.mock('./components/SearchTab/SearchTab', async load => {
  const { SearchTab: RealSearchTab } = await load<typeof import('./components/SearchTab/SearchTab')>()
  return {
    SearchTab: (props: ComponentProps<typeof SearchTab>) => {
      useLayoutEffect(() => {
        search = props
        searchRenders.push(props)
      }, [props])
      return mountSearchTab ? <RealSearchTab {...props} /> : null
    },
  }
})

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

function keywordResponse(title: string): UploadedDocumentSearchResponse {
  return {
    results: [{
      id: archive.id,
      documentId: archive.id,
      title,
      url: archive.url,
      excerpt: 'Night-time service runs daily.',
      sectionIndex: 0,
      matchingSections: 1,
      passages: [],
      matchLocations: [],
      termMatches: [],
    }],
    totalDocuments: 1,
    totalMatchingSections: 1,
  }
}

function conceptualResponse(title: string): ConceptualResponse {
  return {
    availability: 'ready',
    results: [{
      documentId: archive.id,
      title,
      url: archive.url,
      format: 'html',
      provenance: 'conceptual',
      score: 0.5,
      sectionIndex: 0,
      pageIndex: null,
      sectionTitle: null,
      byteStart: 0,
      byteEnd: 30,
      text: 'Night-time service runs daily.',
      context: [],
    }],
    indexedDocuments: 1,
    eligibleDocuments: 1,
    scannedPassages: 1,
  }
}

it('keeps Keyword and Conceptual on the latest submitted scope as the draft changes', async () => {
  const firstKeyword = deferred<UploadedDocumentSearchResponse>()
  const supersededKeyword = deferred<UploadedDocumentSearchResponse>()
  const firstConceptual = deferred<ConceptualResponse>()
  const latestConceptual = deferred<ConceptualResponse>()
  providers.keyword.mockReset()
    .mockReturnValueOnce(firstKeyword.promise)
    .mockReturnValueOnce(supersededKeyword.promise)
    .mockResolvedValue(keywordResponse('Current Keyword result'))
  providers.conceptual.mockReset()
    .mockReturnValueOnce(firstConceptual.promise)
    .mockReturnValueOnce(latestConceptual.promise)
    .mockResolvedValue(conceptualResponse('Current Conceptual result'))

  const submitted = 'evening travel "night–time service"'
  const draft = 'unsubmitted draft'
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  try {
    await act(async () => root.render(<StrictMode><App /></StrictMode>))
    const tab = Array.from(host.querySelectorAll<HTMLButtonElement>('[role="tab"]'))
      .find(button => button.textContent?.includes('Search'))!
    await act(async () => tab.click())
    vi.mocked(parseSearchQuery).mockClear()
    await act(async () => {
      search.onChangeQuery(submitted)
      search.onSubmitSearch()
    })
    expect.soft(parseSearchQuery).toHaveBeenCalledExactlyOnceWith(submitted)
    expect(providers.keyword).toHaveBeenNthCalledWith(1, 'evening travel', 50, undefined,
      ['night-time service'], expect.any(Function), 'all')
    expect(providers.conceptual).toHaveBeenCalledExactlyOnceWith('search_semantic_query', {
      request: {
        query: 'evening travel',
        exactPhrases: ['night–time service'],
        documentUrls: undefined,
        limit: 50,
      },
    })

    await act(async () => search.onChangeQuery(draft))
    expect(providers.keyword).toHaveBeenCalledTimes(1)
    expect(providers.conceptual).toHaveBeenCalledTimes(1)
    const initialRevision = search.searchRequest.revision
    searchRenders.length = 0
    await act(async () => {
      search.onToggleFilter(guide.url)
      search.onToggleFilter(depot.url)
    })
    expect(searchRenders).toContainEqual(expect.objectContaining({
      scopeActive: true,
      searchRequest: expect.objectContaining({ revision: initialRevision }),
      conceptualState: null,
    }))
    const includedRevision = search.searchRequest.revision
    searchRenders.length = 0
    await act(async () => search.onScopeModeChange('exclude'))
    expect(searchRenders).toContainEqual(expect.objectContaining({
      scopeUrls: new Set([archive.url, annex.url]),
      searchRequest: expect.objectContaining({ revision: includedRevision }),
      conceptualState: null,
    }))
    expect(search.query).toBe(draft)
    expect(search.submittedQuery).toBe(submitted)
    expect(providers.keyword).toHaveBeenCalledTimes(3)
    expect(providers.keyword).toHaveBeenNthCalledWith(2, 'evening travel', 100, [depot.url, guide.url],
      ['night-time service'], expect.any(Function), 'all')
    expect(providers.keyword).toHaveBeenNthCalledWith(3, 'evening travel', 100, [annex.url, archive.url],
      ['night-time service'], expect.any(Function), 'all')
    expect(providers.conceptual).toHaveBeenCalledTimes(1)

    await act(async () => {
      firstKeyword.resolve(keywordResponse('Old unfiltered Keyword result'))
      supersededKeyword.resolve(keywordResponse('Old included Keyword result'))
      firstConceptual.resolve(conceptualResponse('Old Conceptual result'))
    })
    expect(search.results.map(result => result.meta.title)).toEqual(['Current Keyword result'])
    expect(search.conceptualState).toEqual({ phase: 'loading' })
    const scopedRequest = {
      request: {
        query: 'evening travel',
        exactPhrases: ['night–time service'],
        documentUrls: [annex.url, archive.url],
        limit: 50,
      },
    }
    expect(providers.conceptual).toHaveBeenCalledTimes(2)
    expect(providers.conceptual).toHaveBeenLastCalledWith('search_semantic_query', scopedRequest)
    await act(async () => latestConceptual.resolve(conceptualResponse('Current Conceptual result')))
    expect(search.conceptualState?.response?.results.map(result => result.title)).toEqual(['Current Conceptual result'])

    // Keyword mode advances the shared revision, so Conceptual resends the same inputs today.
    const scopedRevision = search.searchRequest.revision
    await act(async () => search.onModeChange('broader'))
    expect(search.searchRequest.revision).toBeGreaterThan(scopedRevision)
    expect(providers.keyword).toHaveBeenCalledTimes(4)
    expect(providers.keyword).toHaveBeenLastCalledWith('evening travel', 100, [annex.url, archive.url],
      ['night-time service'], expect.any(Function), 'broader')
    expect(providers.conceptual).toHaveBeenCalledTimes(3)
    expect(providers.conceptual).toHaveBeenLastCalledWith('search_semantic_query', scopedRequest)

    await act(async () => {
      search.onToggleFilter(archive.url)
      search.onToggleFilter(annex.url)
    })
    expect(providers.keyword).toHaveBeenCalledTimes(4)
    expect(search.results).toEqual([])
    expect(providers.conceptual).toHaveBeenCalledTimes(4)
    expect(providers.conceptual).toHaveBeenLastCalledWith('search_semantic_query', {
      request: {
        ...scopedRequest.request,
        documentUrls: [],
      },
    })

    await act(async () => search.onChangeQuery(''))
    expect(search.submittedQuery).toBe('')
    expect(search.conceptualState).toBeNull()
    await act(async () => {
      search.onChangeQuery('"unfinished')
      search.onSubmitSearch()
    })
    expect(search.queryError).toBe('unmatchedQuote')
    expect(search.conceptualState).toBeNull()
    await act(async () => {
      search.onChangeQuery('word '.repeat(129))
      search.onSubmitSearch()
    })
    expect(search.queryError).toBe('tooLong')
    expect(search.conceptualState).toBeNull()
    expect(providers.keyword).toHaveBeenCalledTimes(4)
    expect(providers.conceptual).toHaveBeenCalledTimes(4)

    await act(async () => search.onClearFilters())
    await act(async () => {
      search.onChangeQuery('"night–time service"')
      search.onSubmitSearch()
    })
    expect(providers.keyword).toHaveBeenCalledTimes(5)
    expect(providers.keyword).toHaveBeenLastCalledWith('', 50, undefined,
      ['night-time service'], expect.any(Function), 'broader')
    expect(providers.conceptual).toHaveBeenCalledTimes(5)
    expect(providers.conceptual).toHaveBeenLastCalledWith('search_semantic_query', {
      request: {
        ...scopedRequest.request,
        query: '',
        documentUrls: undefined,
      },
    })
  } finally {
    await act(async () => root.unmount())
    host.remove()
    vi.unstubAllGlobals()
    searchRenders.length = 0
    localStorage.clear()
  }
})

it('restores the selected Passage Map and trail after Reader Back and resets for a new query or scope', async () => {
  const response = {
    ...conceptualResponse('Initial result'),
    results: documents.map(document => ({
      ...conceptualResponse(document.title).results[0],
      documentId: document.id,
      url: document.url,
      text: `Passage from ${document.title}.`,
    })),
    passageNeighborhoods: [[1], [0, 2], [1], []],
  }
  const scoped = {
    ...response,
    results: response.results.slice(0, 3),
    passageNeighborhoods: response.passageNeighborhoods.slice(0, 3),
  }
  providers.keyword.mockReset().mockResolvedValue(keywordResponse('Keyword result'))
  providers.conceptual.mockReset().mockResolvedValueOnce(response).mockResolvedValueOnce(response).mockResolvedValueOnce(scoped)
  mountSearchTab = true
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('CSS', { escape: (value: string) => value.replace(/[^a-zA-Z0-9_-]/g, character => `\\${character}`) })
  const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const tab = (label: string) => [...host.querySelectorAll<HTMLElement>('[role="tab"]')]
    .find(element => (element.querySelector('.tab-nav-label') ?? element).textContent?.trim() === label)!
  const click = (element: HTMLElement) => act(() => element.click())
  const currentView = () => host.querySelector('.search-conceptual-tab .search-mode-value')?.textContent
  const showMap = async () => {
    await click(host.querySelector<HTMLElement>('.search-conceptual-menu button')!)
    const choice = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
      .find(item => item.textContent?.includes('Passage Map'))!
    await click(choice)
  }
  const openPreview = () => host.querySelector<HTMLButtonElement>('.passage-neighborhood-evidence [data-search-opener="primary"]')
  const picker = () => host.querySelector<HTMLSelectElement>('.passage-neighborhood-picker select')
  const trail = () => host.querySelector('.passage-neighborhood-trail [aria-current="step"]')
  const selected = () => host.querySelector('.passage-neighborhood-evidence .result-title')?.textContent
  const recenter = async () => {
    await click(host.querySelectorAll<HTMLElement>('.passage-neighborhood-node')[1])
    await click(host.querySelector<HTMLElement>('.passage-neighborhood-recenter')!)
    expect(trail()?.textContent).toBe('Rank 2')
  }
  const submit = (query: string) => act(() => {
    search.onChangeQuery(query)
    search.onSubmitSearch()
  })
  const expectMapReset = async () => {
    expect(currentView()).toBe('List')
    expect(picker()).toBeNull()
    await showMap()
    expect(picker()?.value).toBe('0')
    expect(trail()).toBeNull()
    expect(selected()).toBe(guide.title)
  }

  try {
    await act(() => root.render(<StrictMode><App /></StrictMode>))
    await click(tab('Search'))
    await submit('coastal habitats')
    await click(tab('Conceptual'))
    await showMap()
    await recenter()
    await click(host.querySelectorAll<HTMLElement>('.passage-neighborhood-node')[2])
    expect(selected()).toBe(depot.title)
    await click(openPreview()!)
    const reader = host.querySelector<HTMLElement>('[aria-label="Reader"]')!
    expect(reader.textContent).toContain(depot.url)
    expect(reader.textContent).toContain('Passage from Depot.')
    expect(picker()).toBeNull()

    await click(reader.querySelector('button')!)
    expect(currentView()).toBe('Passage Map')
    expect(document.activeElement).toBe(openPreview())
    expect(picker()?.value).toBe('1')
    expect(trail()?.textContent).toBe('Rank 2')
    expect(host.querySelector('.passage-neighborhood-trail button')?.textContent).toBe('Rank 1')
    expect(selected()).toBe(depot.title)
    expect(providers.conceptual).toHaveBeenCalledTimes(1)

    await submit('shoreline change')
    await expectMapReset()
    await recenter()
    await act(() => search.onScopeModeChange('exclude'))
    await act(() => search.onToggleFilter(annex.url))
    expect(providers.conceptual).toHaveBeenCalledTimes(3)
    expect(providers.conceptual).toHaveBeenLastCalledWith('search_semantic_query', {
      request: {
        query: 'shoreline change',
        exactPhrases: [],
        documentUrls: [archive.url, depot.url, guide.url],
        limit: 50,
      },
    })
    await expectMapReset()
    expect(picker()?.options).toHaveLength(3)
  } finally {
    await act(() => root.unmount())
    host.remove()
    scrollTo.mockRestore()
    mountSearchTab = false
    vi.unstubAllGlobals()
    searchRenders.length = 0
    localStorage.clear()
  }
})
