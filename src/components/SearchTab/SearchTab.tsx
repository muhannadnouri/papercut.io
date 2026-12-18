import {
  SearchIcon,
  ConceptualIcon,
} from '../icons'
import {
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import {
  Tabs,
  TabList,
  Tab,
  TabPanel,
} from 'react-aria-components'
import { useTranslation } from 'react-i18next'
import type {
  AuthorGroup,
  DocumentScopeMode,
} from '../../hooks/useDocumentFilters'
import type {
  LastSearchInfo,
  SearchPhase,
  SearchQueryError,
} from '../../hooks/useSearch'
import type {
  DocumentInfo,
  SearchMode,
  SearchOpenTarget,
  SearchResult,
} from '../../types/search'
import type { UploadedLibraryOrganization } from '../../uploads/DocumentUploads'
import { ConceptualResults } from '../../search-semantic/ConceptualResults'
import { ConceptualViewMenu } from '../../search-semantic/exploration/ConceptualViewMenu'
import type { ExplorationViewController } from '../../search-semantic/exploration/useExplorationView'
import type { semanticSearchStatus } from '../../search-semantic/semanticSearchStatus'
import type {
  ConceptualResponse,
  ConceptualState,
} from '../../search-semantic/useConceptualSearch'
import { SearchOptionMenu } from './SearchOptionMenu'
import './SearchTab.css'
import { SearchBar } from '../SearchBar/SearchBar'
import { SearchOptions } from '../SearchBar/SearchOptions'
import { SearchResults } from '../SearchResults/SearchResults'
import { SearchScope } from '../SearchScope/SearchScope'

export type SearchResultView = 'keyword' | 'conceptual'

export interface SearchReaderReturn {
  response: ConceptualResponse
  request: { revision: number }
  source: string
  action: string
  visibleLimit: number
}

interface SearchTabProps {
  semanticEnabled: boolean
  semanticStatus: ReturnType<typeof semanticSearchStatus> | 'downloading'
  hasStoredIndex: boolean
  onOpenSearchSettings: () => void
  conceptualState: ConceptualState
  exploration: ExplorationViewController
  resultView: SearchResultView
  searchRequest: { revision: number }
  readerReturn?: SearchReaderReturn
  onSaveReaderReturn?: (target: SearchReaderReturn) => void
  onResultViewChange: (view: SearchResultView) => void
  onViewConceptualResult: (url: string, target: SearchOpenTarget) => void
  mode: SearchMode
  collapsedAuthors: Set<string>
  disabled: boolean
  docFilterLower: string
  documentFilter: string
  filterTitleByUrl: Map<string, string>
  groupedDocs: AuthorGroup[]
  lastSearchInfo: LastSearchInfo | null
  libraryOrganization: UploadedLibraryOrganization
  loading: boolean
  searchFailed: boolean
  searchableDocumentCount: number
  searchPhase: SearchPhase | null
  openingDisabled: boolean
  openingDocumentUrl?: string
  query: string
  queryError: SearchQueryError | null
  results: SearchResult[]
  selectedFilters: Set<string>
  scopeMode: DocumentScopeMode
  scopeUrls: Set<string>
  scopeActive: boolean
  submittedQuery: string
  onChangeQuery: (value: string) => void
  onModeChange: (mode: SearchMode) => void
  onClearFilters: () => void
  onScopeModeChange: (mode: DocumentScopeMode) => void
  onFilterChange: (value: string) => void
  onSubmitSearch: () => void
  onToggleAllInGroup: (docs: DocumentInfo[]) => void
  onToggleAuthor: (author: string) => void
  onToggleFilter: (url: string) => void
  onViewResult: (result: SearchResult, target?: SearchOpenTarget) => void
}

export function SearchTab({
  semanticEnabled,
  semanticStatus,
  hasStoredIndex,
  onOpenSearchSettings,
  conceptualState,
  exploration,
  resultView,
  searchRequest,
  readerReturn,
  onSaveReaderReturn,
  onResultViewChange,
  onViewConceptualResult,
  mode,
  collapsedAuthors,
  disabled,
  docFilterLower,
  documentFilter,
  filterTitleByUrl,
  groupedDocs,
  lastSearchInfo,
  libraryOrganization,
  loading,
  searchFailed,
  searchableDocumentCount,
  searchPhase,
  openingDisabled,
  openingDocumentUrl,
  query,
  queryError,
  results,
  selectedFilters,
  scopeMode,
  scopeUrls,
  scopeActive,
  submittedQuery,
  onChangeQuery,
  onModeChange,
  onClearFilters,
  onScopeModeChange,
  onFilterChange,
  onSubmitSearch,
  onToggleAllInGroup,
  onToggleAuthor,
  onToggleFilter,
  onViewResult,
}: SearchTabProps) {
  const { t } = useTranslation()
  const view = semanticEnabled ? resultView : 'keyword'
  const response = conceptualState?.phase === 'ready' ? conceptualState.response : undefined
  const [returnTarget] = useState(() => view === 'conceptual' &&
    readerReturn?.request === searchRequest && readerReturn.response === response ? readerReturn : undefined)
  const [limits, setLimits] = useState({
    request: searchRequest,
    keyword: 10,
    conceptual: returnTarget?.visibleLimit ?? 10,
  })
  const restoredReaderFocus = useRef(false)
  const resultArea = useRef<HTMLDivElement>(null)
  const positions = useRef<Partial<Record<SearchResultView, number>>>({})
  const restoreScroll = useRef<number | null>(null)
  const revealPresentation = useRef(false)
  if (limits.request !== searchRequest) {
    setLimits({
      request: searchRequest,
      keyword: 10,
      conceptual: 10,
    })
  }
  useLayoutEffect(() => {
    positions.current = {}
    restoreScroll.current = null
  }, [searchRequest])
  useLayoutEffect(() => {
    if (restoreScroll.current !== null) {
      window.scrollTo({
        top: restoreScroll.current,
        behavior: 'instant',
      })
      restoreScroll.current = null
    }
  }, [view])
  useLayoutEffect(() => {
    if (!revealPresentation.current) {
      return
    }
    revealPresentation.current = false
    const results = resultArea.current?.querySelector('.conceptual-results')
    const toolbar = resultArea.current?.querySelector('.search-options-toolbar')
    if (results && toolbar) {
      const top = results.getBoundingClientRect().top - toolbar.getBoundingClientRect().bottom
      if (top < 0) {
        window.scrollTo({
          top: Math.max(0, window.scrollY + top),
          behavior: 'instant',
        })
      }
    }
  }, [exploration.showMap])
  useLayoutEffect(() => {
    if (!returnTarget || restoredReaderFocus.current) {
      return
    }
    restoredReaderFocus.current = true
    if (returnTarget.request !== searchRequest || returnTarget.response !== response || view !== 'conceptual') {
      return
    }
    const card = Array.from(resultArea.current?.querySelectorAll<HTMLElement>('[data-search-source]') ?? [])
      .find(element => element.dataset.searchSource === returnTarget.source && !element.closest('[hidden], [inert]'))
    const openers = Array.from(card?.querySelectorAll<HTMLButtonElement>('button[data-search-opener]') ?? [])
    const exact = openers.find(button => button.dataset.searchOpener === returnTarget.action)
    if (exact) {
      const details = exact.closest('details')
      if (details) {
        details.open = true
      }
    }
    // An expanded context passage may be outside the restored card's initial preview.
    const target = exact ?? openers[0]
    target?.focus({ preventScroll: true })
  }, [returnTarget, response, searchRequest, view])
  const hasDraft = Boolean(submittedQuery && query.trim() !== submittedQuery)
  const submittedNotice = hasDraft && <p className="search-submitted-query" role="status" dir="auto">
    {t('search.results.forQuery', { query: submittedQuery })}
  </p>
  const keywordResults = <SearchResults
    results={results}
    loading={loading}
    searchFailed={searchFailed}
    searchableDocumentCount={searchableDocumentCount}
    searchPhase={searchPhase}
    submittedQuery={submittedQuery}
    lastSearchInfo={lastSearchInfo}
    scopeUrls={scopeUrls}
    scopeActive={scopeActive}
    openingDisabled={openingDisabled}
    openingDocumentUrl={openingDocumentUrl}
    onViewResult={onViewResult}
    visibleLimit={limits.keyword}
    onShowMore={() => setLimits(current => ({
      ...current,
      keyword: current.keyword + 10,
    }))}
    onRetrySearch={(suggestion) => {
      onChangeQuery(suggestion)
      onSubmitSearch()
    }}
  />

  const showConceptualMenu = view === 'conceptual' && !!submittedQuery && !!exploration.map
  const keywordOptions = [
    {
      id: 'all',
      label: t('search.input.allWordsMode'),
    },
    {
      id: 'broader',
      label: t('search.input.broaderMode'),
    },
  ] as const
  const matching = keywordOptions[mode === 'all' ? 0 : 1]
  const presentation = t(exploration.showMap ? 'search.exploration.neighborhood.title' : 'search.exploration.list')
  const resultSelector = semanticEnabled ? (
    <div className="search-result-selector" data-menu={showConceptualMenu || view === 'keyword' ? view : undefined}>
      <TabList className="search-result-tabs" aria-label={t('search.results.views')}>
        <Tab id="keyword" className="search-result-tab search-keyword-tab">
          <SearchIcon className="search-result-tab-icon" />
          <span className="search-mode-label">
            <span dir="auto">{t('search.results.keyword')}</span>
            {view === 'keyword' && <span className="search-mode-value" dir="auto">{matching.label}</span>}
          </span>
          {loading && <span className="spinner" role="img" aria-label={t('search.results.searching')} />}
        </Tab>
        <Tab id="conceptual" className="search-result-tab search-conceptual-tab">
          <ConceptualIcon className="search-result-tab-icon" />
          <span className="search-mode-label">
            <span dir="auto">{t('search.results.conceptual')}</span>
            {showConceptualMenu && <span className="search-mode-value" dir="auto">{presentation}</span>}
          </span>
          {conceptualState?.phase === 'loading' && <span className="spinner" role="img" aria-label={t('search.conceptual.loading')} />}
        </Tab>
      </TabList>
      {view === 'keyword' && <div className="search-keyword-menu">
        <SearchOptionMenu label={t('search.input.modeLabel')} options={keywordOptions} selected={matching} onChange={onModeChange} />
      </div>}
      {showConceptualMenu && <div className="search-conceptual-menu">
        <ConceptualViewMenu exploration={exploration} onChange={() => {
          revealPresentation.current = true
        }} />
      </div>}
    </div>
  ) : undefined
  const searchOptions = <SearchOptions resultSelector={resultSelector} keywordOptions={view === 'keyword'}
    mode={mode} onModeChange={onModeChange} query={query} disabled={disabled} onChange={onChangeQuery} />
  const searchScope = <SearchScope
    groupedDocs={groupedDocs}
    collapsedAuthors={collapsedAuthors}
    docFilterLower={docFilterLower}
    documentFilter={documentFilter}
    libraryOrganization={libraryOrganization}
    selectedFilters={selectedFilters}
    scopeMode={scopeMode}
    filterTitleByUrl={filterTitleByUrl}
    onFilterChange={onFilterChange}
    onToggleFilter={onToggleFilter}
    onToggleAllInGroup={onToggleAllInGroup}
    onToggleAuthor={onToggleAuthor}
    onClearFilters={onClearFilters}
    onScopeModeChange={onScopeModeChange}
  />

  return (
    <section className="tab-panel" role="tabpanel" aria-label={t('search.tabLabel')} data-tab="search"
      onClickCapture={event => {
        const button = event.target instanceof Element
          ? event.target.closest<HTMLButtonElement>('button[data-search-opener]') : null
        const source = button?.closest<HTMLElement>('[data-search-source]')?.dataset.searchSource
        const action = button?.dataset.searchOpener
        if (view === 'conceptual' && response && source && action && button && !button.disabled) {
          onSaveReaderReturn?.({
            response,
            request: searchRequest,
            source,
            action,
            visibleLimit: limits.conceptual,
          })
        }
      }}>
      <SearchBar
        query={query}
        queryError={queryError}
        disabled={disabled}
        loading={loading}
        submittedQuery={submittedQuery}
        onChange={onChangeQuery}
        onSubmit={onSubmitSearch}
      />

      {semanticEnabled ? <Tabs className="search-result-views" ref={resultArea} selectedKey={view}
        onSelectionChange={(key) => {
          if (key !== 'keyword' && key !== 'conceptual') {
            return
          }
          if (key === view) {
            return
          }
          const top = resultArea.current?.getBoundingClientRect().top ?? 0
          const toolbar = resultArea.current?.querySelector('.search-options-toolbar')
          const inset = toolbar ? Number.parseFloat(window.getComputedStyle(toolbar).top) || 0 : 0
          positions.current[view] = window.scrollY
          // Restore each list's place only when switching from the scrolled result bar.
          restoreScroll.current = top <= inset
            ? positions.current[key] ?? Math.max(0, window.scrollY + top - inset) : null
          onResultViewChange(key)
        }}>
        {searchOptions}
        {searchScope}
        {submittedNotice}
        <TabPanel id="keyword" className="search-result-panel" hidden={view !== 'keyword'} shouldForceMount>{keywordResults}</TabPanel>
        <TabPanel id="conceptual" className="search-result-panel" hidden={view !== 'conceptual'} shouldForceMount>
          <ConceptualResults state={conceptualState} submittedQuery={submittedQuery} openingDisabled={openingDisabled}
            exploration={exploration} scopeActive={scopeActive}
            setupStatus={!submittedQuery && !queryError ? semanticStatus : undefined}
            hasStoredIndex={hasStoredIndex} onOpenSearchSettings={onOpenSearchSettings}
            openingDocumentUrl={openingDocumentUrl} onViewDocument={onViewConceptualResult}
            visibleLimit={limits.conceptual}
            onShowMore={() => setLimits(current => ({
              ...current,
              conceptual: current.conceptual + 10,
            }))} />
        </TabPanel>
      </Tabs> : <>{searchOptions}{searchScope}{submittedNotice}{keywordResults}</>}
    </section>
  )
}
