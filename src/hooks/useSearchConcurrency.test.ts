import {
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import type { UploadedDocumentSearchResponse } from '../uploads/DocumentUploads'

const mocked = vi.hoisted(() => ({
  setters: [] as ReturnType<typeof vi.fn>[],
  searchUploadedDocuments: vi.fn(),
}))

vi.mock('react', () => ({
  useState: (initial: unknown) => {
    const setter = vi.fn()
    mocked.setters.push(setter)
    return [initial, setter]
  },
  useRef: (initial: unknown) => ({ current: initial }),
  useCallback: (callback: unknown) => callback,
}))

vi.mock('../uploads/DocumentUploads', () => ({
  searchUploadedDocuments: mocked.searchUploadedDocuments,
}))

import { useSearch } from './useSearch'

function deferredSearch() {
  let resolve!: (value: UploadedDocumentSearchResponse) => void
  const promise = new Promise<UploadedDocumentSearchResponse>((done) => {
    resolve = done
  })
  return {
    promise,
    resolve,
  }
}

function response(totalDocuments: number): UploadedDocumentSearchResponse {
  return {
    results: [],
    totalDocuments,
    totalMatchingSections: 0,
  }
}

beforeEach(() => {
  mocked.setters.length = 0
  mocked.searchUploadedDocuments.mockReset()
})

describe('search request freshness', () => {

  it('ignores an old request when the same query is submitted again', async () => {
    const firstAlpha = deferredSearch()
    const beta = deferredSearch()
    const latestAlpha = deferredSearch()
    mocked.searchUploadedDocuments
      .mockReturnValueOnce(firstAlpha.promise)
      .mockReturnValueOnce(beta.promise)
      .mockReturnValueOnce(latestAlpha.promise)

    const search = useSearch({ current: null })
    const setLastSearchInfo = mocked.setters.at(-1)
    search.handleSearch('alpha')
    search.submitSearch()
    search.handleSearch('beta')
    search.submitSearch()
    search.handleSearch('alpha')
    search.submitSearch()

    firstAlpha.resolve(response(1))
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(setLastSearchInfo).not.toHaveBeenCalledWith(
      expect.objectContaining({ uploadedDocuments: 1 }),
    )

    latestAlpha.resolve(response(3))
    await vi.waitFor(() => expect(setLastSearchInfo).toHaveBeenCalledWith(
      expect.objectContaining({ uploadedDocuments: 3 }),
    ))

    beta.resolve(response(2))
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(setLastSearchInfo).not.toHaveBeenCalledWith(
      expect.objectContaining({ uploadedDocuments: 2 }),
    )
  })

  it('sends broad words and exact phrases to the native provider separately', () => {
    mocked.searchUploadedDocuments.mockResolvedValue(response(0))

    const search = useSearch({ current: null })
    search.handleSearch('anne "green gables" orchard')
    search.submitSearch()

    expect(mocked.searchUploadedDocuments).toHaveBeenCalledWith(
      'anne orchard',
      50,
      undefined,
      ['green gables'],
      expect.any(Function),
      'all',
    )
  })

  it('shows the query-limit error and clears it on a successful retry', async () => {
    mocked.searchUploadedDocuments.mockResolvedValue(response(1))
    const pagefind = { search: vi.fn().mockResolvedValue({ results: [] }) }
    const search = useSearch({ current: pagefind })
    const setQueryError = mocked.setters[2]
    const setSearchFailed = mocked.setters[3]
    search.handleSearch('compass '.repeat(129))
    search.submitSearch()
    await vi.waitFor(() => expect(setQueryError).toHaveBeenLastCalledWith('tooLong'))
    expect(setSearchFailed).toHaveBeenLastCalledWith(false)
    expect(pagefind.search).not.toHaveBeenCalled()
    expect(mocked.searchUploadedDocuments).not.toHaveBeenCalled()
    search.handleSearch('compass')
    search.submitSearch()
    await vi.waitFor(() => expect(mocked.setters.at(-1)).toHaveBeenCalledWith(
      expect.objectContaining({ uploadedDocuments: 1 }),
    ))
    expect(setQueryError).toHaveBeenLastCalledWith(null)
  })

  it('routes broader search only to uploaded documents', () => {
    mocked.searchUploadedDocuments.mockResolvedValue(response(0))
    const pagefind = { search: vi.fn().mockResolvedValue({ results: [] }) }
    const search = useSearch({ current: pagefind }, { mode: 'broader' })

    search.handleSearch('silver compass lantern')
    search.submitSearch()

    expect(pagefind.search).not.toHaveBeenCalled()
    expect(mocked.searchUploadedDocuments).toHaveBeenCalledWith(
      'silver compass lantern', 50, undefined, undefined, expect.any(Function), 'broader',
    )
  })

  it('passes through a verified uploaded typo retry', async () => {
    mocked.searchUploadedDocuments.mockResolvedValue({
      ...response(0),
      suggestedQuery: 'environment',
    })
    const search = useSearch({ current: null })
    const setLastSearchInfo = mocked.setters.at(-1)
    search.handleSearch('enviroment')
    search.submitSearch()
    await vi.waitFor(() => expect(setLastSearchInfo).toHaveBeenCalledWith(
      expect.objectContaining({ suggestedQuery: 'environment' }),
    ))
  })

  it('keeps an uploaded spelling retry while rejecting loose starter hits', async () => {
    mocked.searchUploadedDocuments.mockResolvedValue({
      ...response(0),
      suggestedQuery: 'calendar meeting agenda',
    })
    const pagefind = {
      search: vi.fn().mockResolvedValueOnce({
        results: [{
          id: 'starter',
          data: async () => ({
            id: 'starter',
            url: '/starter',
            meta: { title: 'Starter' },
            excerpt: '<mark>a</mark> guide',
          }),
        }],
      }).mockResolvedValue({ results: [] }),
    }
    const search = useSearch({ current: pagefind })
    const setLastSearchInfo = mocked.setters.at(-1)
    search.handleSearch('calender meeting agenda')
    search.submitSearch()
    await vi.waitFor(() => expect(setLastSearchInfo).toHaveBeenCalledWith(
      expect.objectContaining({
        suggestedQuery: 'calendar meeting agenda',
        starterDocuments: 0,
      }),
    ))
  })

  it('preserves capitalized uploaded terms so names are not silently corrected', () => {
    mocked.searchUploadedDocuments.mockResolvedValue(response(0))
    const search = useSearch({ current: null })
    search.handleSearch('Collonialism')
    search.submitSearch()
    expect(mocked.searchUploadedDocuments).toHaveBeenCalledWith(
      'Collonialism', 50, undefined, undefined, expect.any(Function), 'all',
    )
  })
})

it.each([
  Array.from({ length: 129 }, (_, i) => `word${i}`).join(' '),
  'é'.repeat(4097),
  `extra "${'word '.repeat(128).trim()}"`,
])('rejects over-budget input before either provider and clears the conceptual submission', (query) => {
  const pagefind = { search: vi.fn() }
  const search = useSearch({ current: pagefind })
  search.handleSearch(query)
  search.submitSearch()
  expect(pagefind.search).not.toHaveBeenCalled()
  expect(mocked.searchUploadedDocuments).not.toHaveBeenCalled()
  expect(mocked.setters[2]).toHaveBeenLastCalledWith('tooLong')
  expect(mocked.setters[5]).toHaveBeenLastCalledWith('')
})

it.each(['é'.repeat(4096), 'word '.repeat(128).trim()])('permits budget boundaries through both providers', (query) => {
  mocked.searchUploadedDocuments.mockResolvedValue(response(0))
  const pagefind = { search: vi.fn().mockResolvedValue({ results: [] }) }
  const search = useSearch({ current: pagefind })
  search.handleSearch(query)
  search.submitSearch()
  expect(pagefind.search).toHaveBeenCalledOnce()
  expect(mocked.searchUploadedDocuments).toHaveBeenCalledOnce()
})

it.each([false, true])('ignores keyword hits from before deletion and recounts remaining matches (scoped: %s)', async scoped => {
  const pending = deferredSearch()
  const deletedUrl = '/uploads/deleted.html'
  const keptUrl = '/uploads/kept.html'
  const uploadHit = (url: string) => ({
    id: url,
    documentId: url,
    url,
    title: url,
    excerpt: 'compass',
    sectionIndex: 0,
    matchingSections: 1,
    passages: [],
    matchLocations: [],
    termMatches: [],
  })
  mocked.searchUploadedDocuments
    .mockReturnValueOnce(pending.promise)
    .mockResolvedValue({
      totalDocuments: 1,
      totalMatchingSections: 1,
      results: [uploadHit(keptUrl)],
    })
  const scopeUrls = new Set([deletedUrl, keptUrl])
  const search = useSearch({ current: null }, {
    scopeActive: scoped,
    scopeUrls,
  })
  const setResults = mocked.setters[1]
  const setPhase = mocked.setters[4]
  const setLastSearchInfo = mocked.setters.at(-1)
  search.handleSearch('compass')
  search.submitSearch()
  search.handleSearch('unsubmitted text')
  search.removeResultsForUrls(new Set([deletedUrl]))
  expect(setPhase).toHaveBeenLastCalledWith(null)

  scopeUrls.delete(deletedUrl)
  search.rerunSearch()
  await vi.waitFor(() => expect(setLastSearchInfo).toHaveBeenLastCalledWith(
    expect.objectContaining({
      uploadedDocuments: 1,
      uploadedMatchingSections: 1,
    }),
  ))
  expect(mocked.searchUploadedDocuments).toHaveBeenLastCalledWith(
    'compass', scoped ? 100 : 50, scoped ? [keptUrl] : undefined, undefined, expect.any(Function), 'all',
  )

  pending.resolve({
    totalDocuments: 2,
    totalMatchingSections: 2,
    results: [uploadHit(deletedUrl), uploadHit(keptUrl)],
  })
  await new Promise(resolve => setTimeout(resolve, 0))
  expect(setResults).toHaveBeenLastCalledWith([expect.objectContaining({ url: keptUrl })])
  expect(setLastSearchInfo).toHaveBeenLastCalledWith(expect.objectContaining({ uploadedDocuments: 1 }))
  expect(setPhase).toHaveBeenLastCalledWith(null)
})
