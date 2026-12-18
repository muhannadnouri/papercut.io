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
import { useExplorationView } from './useExplorationView'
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
  return [...host.querySelectorAll('[role=tabpanel]:not([hidden]) .result-title, .conceptual-results > .result-card .result-title')].map(title => title.textContent)
}

function click(element: HTMLElement) {
  return act(() => element.click())
}

function render(state: ConceptualState, query = fixtureQuery) {
  return act(() => root.render(<Results state={state} query={query} />))
}

function Results({ state, query }: {
  state: ConceptualState
  query: string
}) {
  const exploration = useExplorationView(state)
  return <ConceptualResults state={state} exploration={exploration} submittedQuery={query} visibleLimit={10} onViewDocument={open} />
}

it('compares the same ranked response in a passage map, opens evidence, and recenters', async () => {
  const response = fixtureResponse()
  const ready = { phase: 'ready', response } as const
  await render(ready)
  expect(tab('List')?.getAttribute('aria-selected')).toBe('true')
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await click(tab('Passage map')!)

  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  const picker = map.querySelector('select')!
  const nodes = [...map.querySelectorAll<HTMLButtonElement>('.passage-neighborhood-node')]
  expect(map.querySelector('.passage-neighborhood-query')?.textContent).toBe(fixtureQuery)
  expect(map.querySelectorAll('svg line')).toHaveLength(2)
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[0].title)
  expect(picker.options).toHaveLength(response.results.length)
  const list = map.querySelector('.passage-neighborhood-list')!
  expect(list.textContent).toContain(response.results[7].title)
  expect(list.textContent).toContain('Map center')
  await click(list.querySelectorAll<HTMLElement>('button[aria-pressed]')[1])
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[7].title)
  await click(nodes[1])
  expect(nodes[1].getAttribute('aria-pressed')).toBe('true')
  const reveal = list.querySelector<HTMLElement>('.passage-neighborhood-read-compact')!
  const source = map.querySelector<HTMLButtonElement>('.result-card-primary')!
  source.scrollIntoView = vi.fn()
  await click(reveal)
  expect(document.activeElement).toBe(source)
  expect(source.scrollIntoView).toHaveBeenCalledWith({ block: 'start', inline: 'nearest' })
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
  expect(map.querySelector('[aria-current="step"]')?.textContent).toBe('Rank 8')
  await click(tab('List')!)
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await click(tab('Passage map')!)
  expect(picker.value).toBe('7')
  await click(map.querySelector('.passage-neighborhood-trail button')!)
  expect(picker.value).toBe('0')
  expect(document.activeElement).toBe(picker)
  expect(map.querySelector('.passage-neighborhood-trail')).toBeNull()
  expect(invoke).not.toHaveBeenCalled()

  await render({ phase: 'ready', response: { ...response, passageNeighborhoods: undefined } }, 'A replacement query')
  expect(tab('Passage map')).toBeUndefined()
  expect(host.textContent).toContain('Passage map is unavailable for these results.')
  expect(host.querySelector('.passage-neighborhood')).toBeNull()
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await render({ phase: 'ready', response: { ...response, results: response.results.slice(0, 2) } }, 'Narrow scope')
  expect(host.textContent).toContain('Passage map needs at least three results.')
  await render({ phase: 'loading' }, 'Another query')
  expect(host.textContent).not.toContain('Passage map needs')
})

it('handles an isolated anchor and rejects invalid neighborhood references', async () => {
  const response = fixtureResponse()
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

it('skips auxiliary passages in the map and keeps their ranked List entries', async () => {
  const response = fixtureResponse()
  response.passageMapExcluded = [0]
  response.passageNeighborhoods = response.passageNeighborhoods!.map((row, index) =>
    index === 0 ? [] : row.filter(neighbor => neighbor !== 0))
  response.results[1].sectionTitle = 'Key times to wash hands'
  response.results[1].text = 'Before, during, and after preparing food'
  await render({
    phase: 'ready',
    response,
  })
  expect(sourceTitles()[0]).toBe(response.results[0].title)

  await click(tab('Passage map')!)
  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  const picker = map.querySelector('select')!
  expect(picker.value).toBe('1')
  expect(picker.querySelector('option[value="0"]')).toBeNull()
  expect(map.textContent).toContain('Key times to wash hands')
  expect(map.textContent).toContain('Before, during, and after preparing food')

  await click(tab('List')!)
  expect(sourceTitles()[0]).toBe(response.results[0].title)
})

it('switches presentation locally and clears the map when a replacement search or model invalidates the response', async () => {
  const before = fixtureResponse()
  const after = fixtureResponse()
  after.results[0].title = 'New scoped result'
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
  const live = (submission: SubmittedSearch, provider = semantic) => act(() =>
    root.render(<Search submission={submission} provider={provider} />))
  function Search({ submission, provider }: {
    submission: SubmittedSearch
    provider: SemanticSearchController
  }) {
    const state = useConceptualSearch({
      semantic: provider,
      submittedSearch: submission,
      library,
    })
    return <Results state={state} query={`${submission.unquotedText} "tidal flats"`} />
  }

  await live(initial)
  await click(tab('Passage map')!)
  expect(host.querySelector('.passage-neighborhood-query')?.textContent).toBe('coastal habitats "tidal flats"')
  await click(tab('List')!)
  await click(tab('Passage map')!)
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
  expect(tab('Passage map')).toBeUndefined()
  const scoped = {
    ...initial,
    revision: 3,
    unquotedText: 'new scope',
    documentUrls: ['/uploads/guide.pdf'],
  }
  await live(scoped)
  await act(() => finish(before))
  expect(tab('List')?.getAttribute('aria-selected')).toBe('true')
  expect(host.querySelector('.passage-neighborhood')).toBeNull()
  expect(invoke).toHaveBeenCalledTimes(3)
  expect(invoke.mock.lastCall?.[1].request.documentUrls).toEqual(scoped.documentUrls)
  await click(tab('Passage map')!)
  expect(host.querySelector('.passage-neighborhood .result-title')?.textContent).toBe('New scoped result')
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
  expect(tab('Passage map')).toBeUndefined()
  await live(scoped, replacement)
  expect(tab('List')?.getAttribute('aria-selected')).toBe('true')
  await click(tab('Passage map')!)
  expect(host.querySelector<HTMLSelectElement>('.passage-neighborhood-picker select')?.value).toBe('0')
  expect(invoke).toHaveBeenCalledTimes(4)
})

it('explains the search limit without showing an unavailable-map notice on first use', async () => {
  const source = fixtureResponse()
  const response = {
    ...source,
    passageNeighborhoods: undefined,
    results: Array.from({ length: 50 }, (_, index) => ({
      ...source.results[0],
      documentId: String(index),
    })),
  }
  await render({ phase: 'ready', response })
  expect(host.querySelector('.result-group-heading')?.textContent).toContain('50 documents returned (search limit)')
  expect(host.textContent).not.toContain('Passage map is unavailable')
})
