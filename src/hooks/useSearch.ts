import {
  useState,
  useCallback,
  useRef,
} from 'react'
import type {
  PagefindInstance,
  SearchMode,
  SearchResult,
} from '../types/search'
import {
  searchUploadedDocuments,
  type UploadedDocumentSearchResult,
  type UploadedDocumentSearchStage,
} from '../uploads/DocumentUploads'
import {
  normalizeForPhraseMatch,
  sanitizeMarkedExcerpt,
} from '../utils/textUtils'
import {
  buildPhraseExcerpt,
  countPhraseOccurrences,
  docContainsAllPhrases,
  parseSearchQuery,
  searchQueryWithinLimits,
  type DocumentSourceLoader,
} from '../utils/phraseSearch'

// Keep source reads bounded: provider snippets cover most results, and fallback
// excerpts are mainly for the first screenful when Pagefind only returns a heading.
const FUZZY_FALLBACK_EXCERPT_LIMIT = 12

export type SearchPhase = 'indexes' | 'candidates' | 'phrases' | 'evidence' | 'results' | 'excerpts'

const UPLOADED_SEARCH_PHASES: Record<UploadedDocumentSearchStage, SearchPhase> = {
  findingCandidates: 'candidates',
  verifyingPhrases: 'phrases',
  buildingResults: 'evidence',
}

export interface LastSearchInfo {
  mode: SearchMode
  phrases: string[]
  unquotedText: string
  uploadedDocuments: number
  uploadedMatchingSections: number
  starterDocuments: number
  suggestedQuery?: string
}

export type SearchQueryError = 'unmatchedQuote' | 'tooLong'

export interface SubmittedSearch {
  revision: number
  unquotedText: string
  exactPhrases: string[]
  documentUrls: string[] | undefined
}

type SearchRequest = SubmittedSearch | { revision: number }

interface PagefindResultSet {
  results: SearchResult[]
  totalDocuments: number
}

interface UseSearchOptions {
  mode?: SearchMode
  loadDocumentSource?: DocumentSourceLoader
  scopeUrls?: Set<string>
  scopeActive?: boolean
}

interface UseSearchReturn {
  query: string
  results: SearchResult[]
  loading: boolean
  queryError: SearchQueryError | null
  searchFailed: boolean
  searchPhase: SearchPhase | null
  submittedQuery: string
  searchRequest: SearchRequest
  submittedSearch: SubmittedSearch | null
  lastSearchInfo: LastSearchInfo | null
  handleSearch: (searchQuery: string) => void
  rerunSearch: () => void
  submitSearch: () => void
  searchableSourcesRevision: number
  removeResultsForUrls: (urls: ReadonlySet<string>) => void
}

export function useSearch(
  pagefindRef: React.MutableRefObject<PagefindInstance | null>,
  options: UseSearchOptions = {},
): UseSearchReturn {
  const [query, setQuery] = useState('')
  const [results, setResults] = useState<SearchResult[]>([])
  const [queryError, setQueryError] = useState<SearchQueryError | null>(null)
  const [searchFailed, setSearchFailed] = useState(false)
  const [searchPhase, setSearchPhase] = useState<SearchPhase | null>(null)
  const [submittedQuery, setSubmittedQuery] = useState('')
  const [searchRequest, setSearchRequest] = useState<SearchRequest>({ revision: 0 })
  const [searchableSourcesRevision, setSearchableSourcesRevision] = useState(0)
  const [lastSearchInfo, setLastSearchInfo] = useState<LastSearchInfo | null>(null)

  const queryRef = useRef(query)
  const submittedQueryRef = useRef('')
  const latestSearchRequestRef = useRef(0)
  const activeSearchKeyRef = useRef<string>('')
  const scopeUrls = options.scopeUrls
  const hasScope = options.scopeActive ?? Boolean(scopeUrls?.size)

  const performSearch = useCallback(async (rawQuery: string) => {
    const displayQuery = rawQuery.trim()
    const normalized = displayQuery.toLowerCase()
    const scopeList = hasScope ? Array.from(scopeUrls ?? []).sort() : undefined
    const mode = options.mode ?? 'all'
    const searchKey = mode + '\0' + normalized + '\0' + (hasScope ? `scope\0${scopeList?.join('\0') ?? ''}` : 'all')
    if (normalized.length > 0 && activeSearchKeyRef.current === searchKey) {
      return
    }

    // Query text is not a unique identity: A → B → A can leave the first
    // A running. A monotonic id keeps that stale completion from winning.
    const requestId = latestSearchRequestRef.current + 1
    latestSearchRequestRef.current = requestId
    if (normalized.length === 0) {
      setSearchRequest({ revision: requestId })
      activeSearchKeyRef.current = ''
      setResults([])
      setQueryError(null)
      setSearchFailed(false)
      setLastSearchInfo(null)
      setSearchPhase(null)
      return
    }

    const parsedQuery = parseSearchQuery(displayQuery)
    const phrases = parsedQuery.exactPhrases.map(normalizeForPhraseMatch)
    const validationError = parsedQuery.unmatchedQuote ? 'unmatchedQuote'
      : searchQueryWithinLimits(parsedQuery.unquotedText, phrases) ? null : 'tooLong'
    const searchQuery = parsedQuery.providerQuery.toLowerCase()
    submittedQueryRef.current = validationError ? '' : displayQuery
    setSubmittedQuery(submittedQueryRef.current)
    setQueryError(validationError)

    if (validationError || searchQuery.length === 0) {
      setSearchRequest({ revision: requestId })
      activeSearchKeyRef.current = ''
      setResults([])
      setSearchFailed(false)
      setLastSearchInfo(null)
      setSearchPhase(null)
      return
    }

    const submission: SubmittedSearch = {
      revision: requestId,
      unquotedText: parsedQuery.unquotedText,
      exactPhrases: parsedQuery.exactPhrases,
      documentUrls: scopeList,
    }
    setSearchRequest(submission)
    const { unquotedText: uploadedQuery, exactPhrases: displayPhrases, documentUrls } = submission

    if (documentUrls?.length === 0) {
      activeSearchKeyRef.current = ''
      setResults([])
      setSearchFailed(false)
      setLastSearchInfo({
        mode,
        phrases: displayPhrases,
        unquotedText: uploadedQuery,
        uploadedDocuments: 0,
        uploadedMatchingSections: 0,
        starterDocuments: 0,
      })
      setSearchPhase(null)
      return
    }
    const documentScope = documentUrls && new Set(documentUrls)
    activeSearchKeyRef.current = searchKey
    setSearchFailed(false)
    setSearchPhase('indexes')
    try {
      const pagefindPromise = mode === 'all' && pagefindRef.current
        ? searchStarterDocuments(pagefindRef.current, searchQuery, uploadedQuery, () => latestSearchRequestRef.current === requestId)
        : Promise.resolve({ results: [] })
      const uploadPromise = searchUploadedDocuments(
        uploadedQuery,
        documentScope ? 100 : 50,
        documentUrls,
        phrases.length > 0 ? phrases : undefined,
        (stage) => {
          if (latestSearchRequestRef.current === requestId) {
            setSearchPhase(UPLOADED_SEARCH_PHASES[stage])
          }
        },
        mode,
      )
      const [pagefindSearch, uploadedSearch] = await Promise.all([pagefindPromise, uploadPromise])
      if (latestSearchRequestRef.current !== requestId) {
        return
      }

      setSearchPhase('results')
      const pagefind = await pagefindResultsInScope(pagefindSearch.results, documentScope)
      if (latestSearchRequestRef.current !== requestId) {
        return
      }
      let pagefindData = pagefind.results.map((result) => ({
        ...result,
        source: 'starter' as const,
      }))
      const uploadedData = uploadedSearchToResults(uploadedSearch.results, phrases.length === 0)
      if (phrases.length > 0) {
        setSearchPhase('phrases')
        const verdicts = await Promise.all(
          pagefindData.map((result) => (
            docContainsAllPhrases(result.url, phrases, options.loadDocumentSource)
          )),
        )
        if (latestSearchRequestRef.current !== requestId) {
          return
        }
        pagefindData = pagefindData.filter((_, index) => verdicts[index])
        if (pagefindData.length > 0) {
          setSearchPhase('excerpts')
          const [excerpts, matchCounts] = await Promise.all([
            Promise.all(pagefindData.map((result) => (
              buildPhraseExcerpt(result.url, phrases, options.loadDocumentSource)
            ))),
            Promise.all(pagefindData.map((result) => (
              countPhraseOccurrences(result.url, phrases, options.loadDocumentSource)
            ))),
          ])
          if (latestSearchRequestRef.current !== requestId) {
            return
          }
          pagefindData = pagefindData.map((result, index) => (
            excerpts[index]
              ? {
                ...result,
                customExcerpt: excerpts[index] ?? undefined,
                matchCount: matchCounts[index],
              }
              : {
                ...result,
                matchCount: matchCounts[index],
              }
          ))
        }
      }

      const data = [...uploadedData, ...pagefindData]
        .filter(result => !documentScope || documentScope.has(result.url))
      if (latestSearchRequestRef.current !== requestId) {
        return
      }

      let filtered = data
      if (phrases.length === 0 && options.loadDocumentSource) {
        const terms = searchQuery.split(/\s+/).filter(Boolean)
        const fallbackTargets = filtered
          .slice(0, FUZZY_FALLBACK_EXCERPT_LIMIT)
          .map((result, index) => ({
            result,
            index,
          }))
          .filter(({ result }) => !hasUsefulProviderExcerpt(result))
        if (fallbackTargets.length > 0) {
          setSearchPhase('excerpts')
          const excerpts = await Promise.all(
            fallbackTargets.map(({ result }) => buildPhraseExcerpt(result.url, terms, options.loadDocumentSource)),
          )
          if (latestSearchRequestRef.current !== requestId) {
            return
          }
          filtered = filtered.map((result, index) => {
            const targetIndex = fallbackTargets.findIndex((target) => target.index === index)
            const excerpt = targetIndex === -1 ? null : excerpts[targetIndex]
            return excerpt ? {
              ...result,
              customExcerpt: excerpt,
            } : result
          })
        }
      }

      setResults(filtered)
      setLastSearchInfo({
        mode,
        phrases: displayPhrases,
        unquotedText: uploadedQuery,
        uploadedDocuments: uploadedSearch.totalDocuments,
        uploadedMatchingSections: uploadedSearch.totalMatchingSections,
        starterDocuments: phrases.length > 0
          ? filtered.filter((result) => result.source === 'starter').length
          : pagefind.totalDocuments,
        suggestedQuery: uploadedSearch.suggestedQuery,
      })
    } catch (err) {
      if (latestSearchRequestRef.current === requestId) {
        console.error('Search failed:', err)
        setResults([])
        const tooLong = err === 'searchQueryTooLong'
        setQueryError(tooLong ? 'tooLong' : null)
        setSearchFailed(!tooLong)
        setLastSearchInfo(null)
      }
    } finally {
      if (latestSearchRequestRef.current === requestId) {
        activeSearchKeyRef.current = ''
        setSearchPhase(null)
      }
    }
  }, [hasScope, options.loadDocumentSource, options.mode, pagefindRef, scopeUrls])

  const handleSearch = useCallback((searchQuery: string) => {
    setQuery(searchQuery)
    queryRef.current = searchQuery
    setQueryError(null)
    if (searchQuery.trim().length === 0) {
      latestSearchRequestRef.current += 1
      activeSearchKeyRef.current = ''
      submittedQueryRef.current = ''
      setResults([])
      setSubmittedQuery('')
      setSearchFailed(false)
      setLastSearchInfo(null)
      setSearchPhase(null)
    }
  }, [])

  const submitSearch = useCallback(() => {
    performSearch(queryRef.current)
  }, [performSearch])

  const rerunSearch = useCallback(() => {
    if (submittedQueryRef.current.trim().length > 0) {
      performSearch(submittedQueryRef.current)
    }
  }, [performSearch])

  /** Invalidate in-flight keyword results immediately. App reruns the last submission
   * after its Library and scope changes render together, so totals are recomputed once. */
  const removeResultsForUrls = useCallback((urls: ReadonlySet<string>) => {
    if (urls.size === 0) {
      return
    }
    latestSearchRequestRef.current += 1
    activeSearchKeyRef.current = ''
    setResults(current => current.filter(item => !urls.has(item.url)))
    setSearchPhase(null)
    setSearchableSourcesRevision(revision => revision + 1)
  }, [])

  // A filter can render before App reruns the last submission with its new scope.
  let submittedSearch: SubmittedSearch | null = null
  if (submittedQuery && !queryError && 'documentUrls' in searchRequest) {
    const { documentUrls } = searchRequest
    const matchesScope = hasScope
      ? documentUrls?.length === (scopeUrls?.size ?? 0) && documentUrls.every(url => scopeUrls?.has(url))
      : documentUrls === undefined
    if (matchesScope) {
      submittedSearch = searchRequest
    }
  }

  return {
    query,
    results,
    loading: searchPhase !== null,
    queryError,
    searchFailed,
    searchPhase,
    submittedQuery,
    searchRequest,
    submittedSearch,
    lastSearchInfo,
    handleSearch,
    rerunSearch,
    submitSearch,
    searchableSourcesRevision,
    removeResultsForUrls,
  }
}

/** Pagefind's loose candidates can match only a short fragment; require each
 * unquoted term via its exact-token search, retaining stemming and candidate order. */
export async function searchStarterDocuments(pagefind: PagefindInstance, query: string, unquotedText: string, isCurrent = () => true) {
  const found = await pagefind.search(query)
  let results = found.results
  for (const term of new Set(unquotedText.split(/\s+/).filter(Boolean))) {
    if (!isCurrent()) {
      return { results: [] }
    }
    if (results.length === 0) {
      break
    }
    const required = await pagefind.search(`"${term}"`)
    const ids = new Set(required.results.map((result) => result.id))
    results = results.filter((result) => ids.has(result.id))
  }
  return { results }
}

export async function pagefindResultsInScope(
  results: { id: string;
    data: () => Promise<SearchResult> }[],
  scopeUrls?: Set<string>,
  scopeActive = Boolean(scopeUrls?.size),
): Promise<PagefindResultSet> {
  if (!scopeActive) {
    return {
      results: await Promise.all(results.slice(0, 50).map((r) => r.data())),
      totalDocuments: results.length,
    }
  }
  if (!scopeUrls?.size) {
    return {
      results: [],
      totalDocuments: 0,
    }
  }

  const scoped: SearchResult[] = []
  let totalDocuments = 0
  for (const result of results) {
    const data = await result.data()
    if (!scopeUrls.has(data.url)) {
      continue
    }
    totalDocuments += 1
    if (scoped.length < 50) {
      scoped.push(data)
    }
  }
  return {
    results: scoped,
    totalDocuments,
  }
}

function uploadedSearchToResult(
  result: UploadedDocumentSearchResult,
  includeSectionCount = true,
): SearchResult {
  return {
    id: result.id,
    url: result.url,
    meta: { title: result.title },
    excerpt: sanitizeUploadedExcerpt(result.excerpt),
    sectionIndex: result.sectionIndex,
    pageIndex: result.pageIndex,
    matchCount: result.matchCount ?? (includeSectionCount ? result.matchingSections : undefined),
    matchScope: result.matchScope,
    matchingSections: result.matchingSections,
    passages: result.passages.map((passage) => ({
      ...passage,
      excerpt: sanitizeUploadedExcerpt(passage.excerpt),
    })),
    matchLocations: result.matchLocations,
    termMatches: result.termMatches,
    source: 'upload',
    sub_results: result.sectionTitle
      ? [{
        url: result.url,
        title: result.sectionTitle,
      }]
      : undefined,
  }
}

function uploadedSearchToResults(
  results: UploadedDocumentSearchResult[],
  includeSectionCount = true,
): SearchResult[] {
  return results.map((result) => uploadedSearchToResult(result, includeSectionCount))
}

function sanitizeUploadedExcerpt(excerpt: string): string {
  return sanitizeMarkedExcerpt(excerpt)
}

// Provider snippets can collapse to the section heading for generated EPUB
// pages. Treat those as missing so we only fetch source text when the existing
// snippet would not help the user decide whether to open the result.
function hasUsefulProviderExcerpt(result: SearchResult): boolean {
  const sectionTitle = result.sub_results?.[0]?.title
  return Boolean(
    usefulExcerpt(result.sub_results?.[0]?.excerpt, sectionTitle)
      ?? usefulExcerpt(result.excerpt, sectionTitle),
  )
}

// Compares rendered text, not raw markup, because snippets may wrap matches in
// <mark> while section titles are plain strings.
function usefulExcerpt(excerpt: string | undefined, sectionTitle: string | undefined): string | null {
  if (!excerpt) {
    return null
  }
  if (plainText(excerpt) === plainText(sectionTitle)) {
    return null
  }
  return excerpt
}

// Small DOM-based text extraction keeps HTML entities and <mark> tags from
// affecting duplicate-snippet checks.
function plainText(html?: string): string {
  if (!html) {
    return ''
  }
  if (typeof DOMParser === 'undefined') {
    return html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim()
  }
  const doc = new DOMParser().parseFromString(html, 'text/html')
  return (doc.body.textContent ?? '').replace(/\s+/g, ' ').trim()
}
