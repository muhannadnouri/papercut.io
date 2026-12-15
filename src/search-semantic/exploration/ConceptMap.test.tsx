// @vitest-environment jsdom
import { act } from 'react'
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
import '../../i18n'
import type { DocumentInfo } from '../../types/search'
import type { SubmittedSearch } from '../../hooks/useSearch'
import { ConceptualResults } from '../ConceptualResults'
import {
  useConceptualSearch,
  type ConceptualResponse,
  type ConceptualState,
} from '../useConceptualSearch'
import type { SemanticSearchController } from '../useSemanticSearch'
import {
  fixtureQuery,
  fixtureResponse,
} from './evaluation/fixture'

const invoke = vi.hoisted(() => vi.fn())
vi.mock('@tauri-apps/api/core', () => ({
  invoke,
  isTauri: () => true,
}))

let root: Root
let host: HTMLDivElement
const open = vi.fn()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  open.mockClear()
  invoke.mockReset()
})

afterEach(async () => {
  await act(() => root.unmount())
  host.remove()
  vi.unstubAllGlobals()
})

function tab(label: string) {
  return [...host.querySelectorAll<HTMLElement>('[role="tab"]')].find(element => element.textContent === label)
}

function sourceTitles() {
  const scope = host.querySelector('.concept-map-sources') ?? host
  return [...scope.querySelectorAll('.result-title')].map(title => title.textContent)
}

function click(element: HTMLElement) {
  return act(() => element.click())
}

function render(state: ConceptualState, query = fixtureQuery) {
  return act(() => root.render(<ConceptualResults state={state} submittedQuery={query} visibleLimit={10} onViewDocument={open} />))
}

it('compares the same ranked response in a passage map, opens evidence, and recenters', async () => {
  const response = { ...fixtureResponse(false, true), exploration: undefined }
  const ready = { phase: 'ready', response } as const
  await render(ready)
  expect(tab('Results')?.getAttribute('aria-selected')).toBe('true')
  expect(tab('Grouped results')).toBeUndefined()
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await click(tab('Passage map')!)

  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  const picker = map.querySelector('select')!
  const nodes = [...map.querySelectorAll<HTMLButtonElement>('.passage-neighborhood-node')]
  expect(map.querySelector('.passage-neighborhood-query')?.textContent).toBe(fixtureQuery)
  expect(map.querySelectorAll('svg line')).toHaveLength(2)
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[0].title)
  expect(picker.options).toHaveLength(response.results.length)
  await click(nodes[1])
  expect(nodes[1].getAttribute('aria-pressed')).toBe('true')
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[7].title)
  await click(map.querySelector('.result-card-primary')!)
  expect(open).toHaveBeenCalledWith(response.results[7].url, expect.objectContaining({
    pageIndex: response.results[7].pageIndex,
    text: response.results[7].text,
  }))
  await click(map.querySelector('.passage-neighborhood-recenter')!)
  expect(document.activeElement).toBe(picker)
  expect(picker.value).toBe('7')
  expect(map.querySelector('.passage-neighborhood-recenter')).toBeNull()
  expect(invoke).not.toHaveBeenCalled()

  await render({ phase: 'ready', response: { ...response, passageNeighborhoods: undefined } }, 'A replacement query')
  expect(tab('Passage map')).toBeUndefined()
  expect(host.querySelector('.passage-neighborhood')).toBeNull()
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
})

it('handles an isolated anchor and rejects invalid neighborhood references', async () => {
  const response = fixtureResponse(false, true)
  response.passageNeighborhoods![0] = []
  await render({ phase: 'ready', response })
  await click(tab('Passage map')!)
  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  expect(map.textContent).toContain('No close matches for this passage')
  const picker = map.querySelector('select')!
  await act(() => {
    picker.value = '7'
    picker.dispatchEvent(new Event('change', { bubbles: true }))
  })
  expect(map.querySelectorAll('svg line')).toHaveLength(2)
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[7].title)

  await render({ phase: 'ready', response: {
    ...response, passageNeighborhoods: [[0], ...response.passageNeighborhoods!.slice(1)],
  } })
  expect(tab('Passage map')).toBeUndefined()
})

it('explains why grouping was withheld for the current response and keeps ranked sources', async () => {
  const response = { ...fixtureResponse(), exploration: undefined }
  for (const [reason, message] of [
    ['too-few-results', 'At least four returned documents are needed'],
    ['time-budget', 'Too little search time remained'],
    ['invalid-input', 'could not be validated'],
    ['no-distinct-groups', 'did not form sufficiently distinct topic groups'],
    ['no-reciprocal-pairs', 'No two passages were each other’s closest match'],
    ['no-rank-eligible-pairs', 'None of the closest-match pairs met the rank limits'],
    ['no-shared-query-term', 'No pair within the rank limits shared an eligible query term'],
    ['no-query-evidence', 'Too few returned passages shared terms with the query'],
    ['insufficient-labeled-groups', 'No topic had a distinct label supported by its passages'],
  ] as const) {
    await render({
      phase: 'ready',
      response: { ...response, explorationUnavailableReason: reason },
    })
    expect(tab('Grouped results')).toBeUndefined()
    expect(host.querySelector('.exploration-unavailable[role="status"]')?.textContent).toContain(message)
    expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  }
  await render({ phase: 'loading', response: { ...response, explorationUnavailableReason: 'time-budget' } })
  expect(host.querySelector('.exploration-unavailable')).toBeNull()
  await render({ phase: 'ready', response: fixtureResponse() })
  expect(tab('Grouped results')).toBeDefined()
  expect(host.querySelector('.exploration-unavailable')).toBeNull()
})

it('defaults to ranked Results and opens ranked members and nearby evidence through the original targets', async () => {
  const response = fixtureResponse()
  response.results[2].context[0].text = 'Earlier observations were recorded. The survey recorded the same sites in two seasons.'
  response.results[2].context.push({
    text: 'The sites were visited again. A table lists later observations.',
    sectionIndex: 3,
    pageIndex: 4,
    byteStart: 0,
    byteEnd: 62,
    sectionTitle: null,
  })
  await render({
    phase: 'ready',
    response,
  })
  expect(tab('Results')?.getAttribute('aria-selected')).toBe('true')
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  const rankedDisclosure = host.querySelector<HTMLDetailsElement>('details')!
  expect(rankedDisclosure.open).toBe(false)
  rankedDisclosure.open = true
  await click(tab('Grouped results')!)
  expect(tab('Grouped results')?.getAttribute('aria-selected')).toBe('true')
  expect(host.querySelector('.concept-map-query')?.textContent).toBe(fixtureQuery)
  expect(host.querySelector('.concept-map-coverage')?.textContent).toContain('13 returned · 550 indexed in scope · 6 topic groups')
  expect(host.textContent).not.toContain('More documents may be relevant')
  const topics = [...host.querySelectorAll<HTMLButtonElement>('.concept-map-topic')]
  expect(topics).toHaveLength(6)
  expect(topics[0]?.getAttribute('aria-pressed')).toBe('false')
  expect(sourceTitles()).toEqual([])
  expect(host.querySelector('.concept-map-sources')?.textContent).toContain('Select a topic')
  topics[2].focus()
  await click(topics[2])
  expect(document.activeElement).toBe(topics[2])
  expect(topics[2]?.getAttribute('aria-pressed')).toBe('true')
  expect(host.querySelector('.concept-map-sources')?.id).toBe(topics[2].getAttribute('aria-controls'))
  expect(sourceTitles()).toEqual(['Coastal plant guide', 'Seeds and shorelines'])

  const card = host.querySelector<HTMLElement>('.concept-map-sources .result-card')!
  const original = response.results[2]
  expect(card.textContent).toContain('Page 4')
  expect(card.querySelector<HTMLDetailsElement>('details')?.open).toBe(true)
  const nearby = card.querySelector<HTMLButtonElement>('.conceptual-context-block .result-card-primary')!
  expect(nearby.textContent).toContain('The survey recorded the same sites in two seasons.')
  expect(nearby.textContent).not.toContain('Earlier observations')
  expect(card.textContent).toContain('The sites were visited again.')
  expect(card.textContent).not.toContain('A table lists later observations')
  await click(card.querySelector<HTMLButtonElement>('.result-card-primary')!)
  await click(nearby)
  expect(open).toHaveBeenNthCalledWith(1, original.url, {
    text: original.text,
    sectionIndex: original.sectionIndex,
    pageIndex: original.pageIndex,
  })
  expect(open).toHaveBeenNthCalledWith(2, original.url, {
    text: original.context[0].text,
    sectionIndex: original.context[0].sectionIndex,
    pageIndex: original.context[0].pageIndex,
  })
  expect(host.querySelector('.concept-map-other')).toBeNull()
  expect(host.querySelector('.concept-map-edges')).toBeNull()
  await click(tab('Results')!)
  expect(host.querySelector('.concept-map')).toBeNull()
  expect(host.querySelector('details')).toBe(rankedDisclosure)
  expect(rankedDisclosure.open).toBe(true)
  expect(sourceTitles()).toContain('Shore temperatures')
})

it('shows exact passages and original ranks for the current response on demand', async () => {
  const response: ConceptualResponse = {
    ...fixtureResponse(),
    explorationRankRejectedPairs: [
      {
        resultIndices: [3, 11],
        check: { status: 'passes', label: 'Shore habitats' },
        queryTerms: [
          { term: 'shore', matches: [true, true], shared: { status: 'eligible' } },
          { term: 'water', matches: [true, true], shared: { status: 'too-common', documents: 9 } },
          { term: 'marsh', matches: [true, false] },
        ],
      },
      [5, 999],
      [10, 7],
    ],
  }
  await render({ phase: 'ready', response })
  const details = host.querySelector<HTMLDetailsElement>('.exploration-rank-inspection')!
  expect(details.querySelector('summary')?.textContent).toBe('Inspect pairs outside rank limits')
  expect(details.open).toBe(false)
  expect(details.querySelector('.exploration-rank-pair')).toBeNull()
  await act(() => {
    details.open = true
    details.dispatchEvent(new Event('toggle'))
  })
  const passages = [...details.querySelectorAll('.exploration-rank-pair > div')]
  expect(details.querySelector('.exploration-rank-check')?.textContent).toBe('Passes both checks · Shore habitats')
  expect(passages[0].querySelector('.exploration-rank-terms')?.textContent).toContain('shore, water, marsh')
  expect(passages[1].querySelector('.exploration-rank-terms')?.textContent).toContain('shore, water')
  expect(passages[1].querySelector('.exploration-rank-terms')?.textContent).not.toContain('marsh')
  const shared = details.querySelector('.exploration-shared-terms')?.textContent
  expect(shared).toContain('shore · Counts toward grouping')
  expect(shared).toContain(`water · In 9 of ${response.results.length} results`)
  expect(passages).toHaveLength(2)
  for (const [position, index] of [3, 11].entries()) {
    expect(passages[position].querySelector('strong')?.textContent).toBe(`Rank ${index + 1}`)
    expect(passages[position].querySelector('bdi')?.textContent).toBe(response.results[index].title)
    expect(passages[position].querySelector('p[dir="auto"]')?.textContent).toBe(response.results[index].text)
  }
  await render({ phase: 'ready', response: { ...response, explorationRankRejectedPairs: [[4, 6]] } })
  expect(details.open).toBe(false)
  expect(details.querySelector('.exploration-rank-pair')).toBeNull()
  await render({ phase: 'loading', response })
  expect(host.querySelector('.exploration-rank-inspection')).toBeNull()
  await render({
    phase: 'ready',
    response: { ...response, exploration: undefined, explorationUnavailableReason: 'no-rank-eligible-pairs' },
  })
  expect(host.querySelector('.exploration-rank-inspection summary')).not.toBeNull()
  expect(tab('Grouped results')).toBeUndefined()
})

it('only renders grouped results for an eligible ready response with a complete ordered partition', async () => {
  const response = fixtureResponse()
  const map = response.exploration!
  const invalid: ConceptualResponse[] = [
    {
      ...response,
      exploration: undefined,
    },
    {
      ...response,
      results: [],
    },
    {
      ...response,
      results: response.results.slice(0, 1),
    },
    {
      ...response,
      exploration: {
        ...map,
        groups: [],
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        groups: [...map.groups, map.groups[0]],
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        ungroupedResultIndices: [],
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        ungroupedResultIndices: [6, 7],
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        ungroupedResultIndices: [13],
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        groups: [...map.groups].reverse(),
      },
    },
    {
      ...response,
      exploration: {
        ...map,
        groups: [{
          ...map.groups[0],
          resultIndices: [0, 8, 7],
        }, ...map.groups.slice(1)],
      },
    },
  ]
  for (const value of invalid) {
    await render({
      phase: 'ready',
      response: value,
    })
    expect(tab('Grouped results')).toBeUndefined()
  }
  await render({
    phase: 'fallback',
    reason: 'partial',
    response: {
      ...response,
      availability: 'partial',
      eligibleDocuments: 551,
    },
  })
  expect(tab('Grouped results')).toBeUndefined()
  expect(sourceTitles()).toEqual([])
  await render({
    phase: 'loading',
    response,
  })
  expect(tab('Grouped results')).toBeUndefined()
  await render({
    phase: 'ready',
    response,
  }, '')
  expect(tab('Grouped results')).toBeUndefined()
})

it('keeps a long submitted query intact in the stacked layout', async () => {
  const query = fixtureQuery.repeat(7)
  await render({
    phase: 'ready',
    response: fixtureResponse(),
  }, query)
  await click(tab('Grouped results')!)
  expect(host.querySelector('.concept-map-graph')?.getAttribute('data-stacked')).toBe('true')
  expect(host.querySelector('.concept-map-query')?.textContent).toBe(query)
})

it('accepts a single sparse topic and keeps ungrouped cards in ranked Results', async () => {
  const response = fixtureResponse()
  const results = Array.from({ length: 50 }, (_, index) => ({
    ...response.results[index % response.results.length],
    documentId: String(index),
  }))
  const exploration = {
    groups: [
      {
        id: 0,
        label: 'Coral bleaching',
        resultIndices: [0, 2],
      },
    ],
    ungroupedResultIndices: results.map((_, index) => index).filter(index => index !== 0 && index !== 2),
  }
  await render({
    phase: 'ready',
    response: {
      ...response,
      results,
      exploration,
    },
  })
  await click(tab('Grouped results')!)
  expect(host.textContent).toContain('More documents may be relevant')
  expect(host.querySelector('.concept-map-coverage')?.textContent).toContain('50 returned · 550 indexed in scope')
  await click(host.querySelector<HTMLButtonElement>('.concept-map-topic')!)
  expect(sourceTitles()).toEqual([results[0].title, results[2].title])
  expect(host.querySelector('.concept-map-other')).toBeNull()
  await click(tab('Results')!)
  expect(sourceTitles()).toEqual(results.slice(0, 10).map(result => result.title))
})

it('switches presentation locally and clears old topics on new queries, scope, model or reader return', async () => {
  const before = fixtureResponse()
  const after = fixtureResponse(true)
  invoke.mockResolvedValueOnce(before).mockResolvedValue(after)
  const library: DocumentInfo[] = []
  const initial = {
    revision: 1,
    unquotedText: 'coastal habitats',
    exactPhrases: ['tidal flats'],
    documentUrls: undefined,
  }
  const semantic = {
    enabled: true,
    format: 'float32',
    provider: {
      compiled: true,
      activeFormat: 'float32',
    },
  } as SemanticSearchController
  const live = (submission: SubmittedSearch, provider = semantic, showSearch = true) => act(() =>
    root.render(<Search submission={submission} provider={provider} showSearch={showSearch} />))
  function Search({ submission, provider, showSearch }: {
    submission: SubmittedSearch
    provider: SemanticSearchController
    showSearch: boolean
  }) {
    const state = useConceptualSearch({
      semantic: provider,
      submittedSearch: submission,
      library,
    })
    return showSearch
      ? <ConceptualResults state={state} onViewDocument={open}
        submittedQuery={`${submission.unquotedText} "tidal flats"`} />
      : null
  }

  await live(initial)
  await click(tab('Grouped results')!)
  expect(host.querySelector('.concept-map-query')?.textContent).toBe('coastal habitats "tidal flats"')
  await click(tab('Results')!)
  await click(tab('Grouped results')!)
  expect(invoke).toHaveBeenCalledTimes(1)

  let finish!: (value: ConceptualResponse) => void
  const pending = new Promise<ConceptualResponse>(resolve => {
    finish = resolve
  })
  invoke.mockReturnValueOnce(pending)
  await live({
    ...initial,
    revision: 2,
    unquotedText: 'old scope',
  })
  expect(tab('Grouped results')).toBeUndefined()
  const scoped = {
    ...initial,
    revision: 3,
    unquotedText: 'new scope',
    documentUrls: ['/uploads/guide.pdf'],
  }
  await live(scoped)
  await act(() => finish(before))
  expect(tab('Results')?.getAttribute('aria-selected')).toBe('true')
  expect(host.textContent).not.toContain('Coral bleaching')
  expect(invoke).toHaveBeenCalledTimes(3)
  expect(invoke.mock.lastCall?.[1].request.documentUrls).toEqual(scoped.documentUrls)
  await click(tab('Grouped results')!)
  expect(host.textContent).toContain('ابيضاض الشعاب المرجانية')
  const replacement: SemanticSearchController = {
    ...semantic,
    format: 'dynamic-int8',
    provider: {
      ...semantic.provider!,
      activeFormat: 'dynamic-int8',
    },
  }
  await live(scoped, {
    ...replacement,
    provider: {
      ...replacement.provider!,
      activeFormat: null,
    },
  })
  expect(tab('Grouped results')).toBeUndefined()
  await live(scoped, replacement)
  expect(tab('Results')?.getAttribute('aria-selected')).toBe('true')
  await click(tab('Grouped results')!)
  await live(scoped, replacement, false)
  await live(scoped, replacement)
  expect(tab('Results')?.getAttribute('aria-selected')).toBe('true')
  expect(invoke).toHaveBeenCalledTimes(4)
})
