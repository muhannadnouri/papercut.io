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
import { ConceptualViewMenu } from './ConceptualViewMenu'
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
  vi.stubGlobal('CSS', { escape: (value: string) => value.replace(/[^a-zA-Z0-9_-]/g, character => `\\${character}`) })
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

function trigger() {
  return host.querySelector<HTMLButtonElement>('.search-option-trigger')
}

async function selectView(label: string) {
  await click(trigger()!)
  const item = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
    .find(element => element.textContent?.includes(label))
  await click(item!)
}

function sourceTitles() {
  return [...host.querySelectorAll('.exploration-ranked:not([hidden]) .result-title, .conceptual-results > .result-card .result-title')].map(title => title.textContent)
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
  return <>
    {query && exploration.map && <ConceptualViewMenu exploration={exploration} />}
    <ConceptualResults state={state} exploration={exploration} submittedQuery={query} visibleLimit={10} onViewDocument={open} />
  </>
}

it('compares the same ranked response in a passage map, opens evidence, and recenters', async () => {
  const response = fixtureResponse()
  const ready = {
    phase: 'ready',
    response,
  } as const
  await render(ready)
  expect(trigger()?.getAttribute('aria-label')).toContain('List')
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await selectView('Passage Map')

  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  const picker = map.querySelector('select')!
  const nodes = [...map.querySelectorAll<HTMLButtonElement>('.passage-neighborhood-node')]
  expect(map.textContent).not.toContain(fixtureQuery)
  expect(map.querySelectorAll('svg line')).toHaveLength(2)
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[0].title)
  expect(picker.options).toHaveLength(response.results.length)
  const list = map.querySelector('.passage-neighborhood-list')!
  expect(list.textContent).toContain(response.results[7].title)
  expect(list.textContent).toContain('Map Center')
  await click(list.querySelectorAll<HTMLElement>('button[aria-pressed]')[1])
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[7].title)
  await click(nodes[1])
  expect(nodes[1].getAttribute('aria-pressed')).toBe('true')
  const reveal = list.querySelector<HTMLElement>('.passage-neighborhood-jump')!
  const heading = map.querySelector<HTMLElement>('.passage-neighborhood-evidence-heading')!
  const source = map.querySelector<HTMLButtonElement>('[data-search-opener="primary"]')!
  const context = map.querySelector<HTMLDetailsElement>('.conceptual-context')!
  expect(heading.textContent).toBe('Passage Preview')
  expect(reveal.textContent).toBe('Jump to Preview')
  expect(source.textContent).toBe('Open Passage')
  expect(source.firstElementChild?.tagName).toBe('svg')
  expect(source.firstElementChild?.getAttribute('aria-hidden')).toBe('true')
  expect(context.open).toBe(false)
  expect(context.querySelector('.conceptual-context-block-matched')).toBeNull()
  expect(context.querySelector('[data-search-opener^="context:"]')).not.toBeNull()
  expect(map.querySelector('.conceptual-passage-preview .result-excerpt')?.textContent).toBe(response.results[7].text)
  heading.scrollIntoView = vi.fn()
  await click(reveal)
  expect(document.activeElement).toBe(heading)
  expect(heading.scrollIntoView).toHaveBeenCalledWith({ block: 'start' })
  expect(open).not.toHaveBeenCalled()
  await click(source)
  expect(open).toHaveBeenCalledWith(response.results[7].url, expect.objectContaining({
    pageIndex: response.results[7].pageIndex,
    text: response.results[7].text,
  }))
  const recenter = map.querySelector<HTMLButtonElement>('.passage-neighborhood-recenter')!
  expect(recenter.textContent).toBe('Center Map Here')
  await click(recenter)
  expect(document.activeElement).toBe(picker)
  expect(picker.value).toBe('7')
  expect(map.querySelector('.passage-neighborhood-recenter')).toBeNull()
  expect(map.querySelector('[aria-current="step"]')?.textContent).toBe('Rank 8')
  await selectView('List')
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await selectView('Passage Map')
  expect(picker.value).toBe('7')
  await click(map.querySelector('.passage-neighborhood-trail button')!)
  expect(picker.value).toBe('0')
  expect(document.activeElement).toBe(picker)
  expect(map.querySelector('.passage-neighborhood-trail')).toBeNull()
  expect(invoke).not.toHaveBeenCalled()

  await render({
    phase: 'ready',
    response: {
      ...response,
      passageNeighborhoods: undefined,
    },
  }, 'A replacement query')
  expect(trigger()).toBeNull()
  expect(host.textContent).toContain('Passage Map is unavailable for these results.')
  expect(host.querySelector('.passage-neighborhood')).toBeNull()
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  await render({
    phase: 'ready',
    response: {
      ...response,
      results: response.results.slice(0, 2),
    },
  }, 'Narrow scope')
  expect(host.textContent).toContain('Passage Map needs at least three results.')
  await render({ phase: 'loading' }, 'Another query')
  expect(host.textContent).not.toContain('Passage Map needs')
})

it('handles an isolated anchor and rejects invalid neighborhood references', async () => {
  const response = fixtureResponse()
  response.passageNeighborhoods![0] = []
  await render({
    phase: 'ready',
    response,
  })
  await selectView('Passage Map')
  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  expect(map.querySelector('.passage-neighborhood-empty [role="status"]')?.textContent).toBe('No related passages for this result.')
  expect(map.querySelector('.passage-neighborhood-jump')).toBeNull()
  expect(map.querySelector('[data-search-opener="primary"]')?.textContent).toBe('Open Passage')
  const recovery = map.querySelector<HTMLButtonElement>('.passage-neighborhood-empty button')!
  expect(recovery.textContent).toBe('Back to List')
  await click(recovery)
  expect(trigger()?.getAttribute('aria-label')).toContain('List')
  expect(sourceTitles()).toEqual(response.results.slice(0, 10).map(result => result.title))
  expect(document.activeElement).toBe(host.querySelector('.exploration-ranked [data-search-opener="primary"]'))
  expect(invoke).not.toHaveBeenCalled()
  await selectView('Passage Map')
  const picker = map.querySelector('select')!
  await act(() => {
    picker.value = '7'
    picker.dispatchEvent(new Event('change', { bubbles: true }))
  })
  expect(map.querySelectorAll('svg line')).toHaveLength(2)
  expect(map.querySelector('.result-title')?.textContent).toBe(response.results[7].title)

  await render({
    phase: 'ready',
    response: {
      ...response,
      passageNeighborhoods: [[0], ...response.passageNeighborhoods!.slice(1)],
    },
  })
  expect(trigger()).toBeNull()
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

  await selectView('Passage Map')
  const map = host.querySelector<HTMLElement>('.passage-neighborhood')!
  const picker = map.querySelector('select')!
  expect(picker.value).toBe('1')
  expect(picker.querySelector('option[value="0"]')).toBeNull()
  expect(map.textContent).toContain('Key times to wash hands')
  expect(map.textContent).toContain('Before, during, and after preparing food')

  await selectView('List')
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
  await selectView('Passage Map')
  expect(host.querySelector('.passage-neighborhood')?.textContent).not.toContain('coastal habitats "tidal flats"')
  await selectView('List')
  await selectView('Passage Map')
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
  expect(trigger()).toBeNull()
  const scoped = {
    ...initial,
    revision: 3,
    unquotedText: 'new scope',
    documentUrls: ['/uploads/guide.pdf'],
  }
  await live(scoped)
  await act(() => finish(before))
  expect(trigger()?.getAttribute('aria-label')).toContain('List')
  expect(host.querySelector('.passage-neighborhood')).toBeNull()
  expect(invoke).toHaveBeenCalledTimes(3)
  expect(invoke.mock.lastCall?.[1].request.documentUrls).toEqual(scoped.documentUrls)
  await selectView('Passage Map')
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
  expect(trigger()).toBeNull()
  await live(scoped, replacement)
  expect(trigger()?.getAttribute('aria-label')).toContain('List')
  await selectView('Passage Map')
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
  await render({
    phase: 'ready',
    response,
  })
  expect(host.querySelector('.result-group-heading')?.textContent).toContain('50 documents returned (search limit)')
  expect(host.textContent).not.toContain('Passage Map is unavailable')
})
