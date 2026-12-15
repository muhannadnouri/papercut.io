import {
  useState,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'
import {
  Tab,
  TabList,
  TabPanel,
  Tabs,
} from 'react-aria-components'
import type { ConceptualResponse } from '../useConceptualSearch'
import { ConceptMap } from './ConceptMap'
import { PassageNeighborhood } from './PassageNeighborhood'
import { RankRejectedPairs } from './RankRejectedPairs'
import {
  usableExploration,
  usableNeighborhoods,
} from './types'

type ExplorationView = 'groups' | 'passages'

export function ExplorationViews({ response, query, ranked, renderSources }: {
  response: ConceptualResponse | undefined
  query: string
  ranked: ReactNode
  renderSources: (indices: number[]) => ReactNode
}) {
  const { t } = useTranslation()
  const [selection, setSelection] = useState<{ response: ConceptualResponse; view: ExplorationView }>()
  if (selection && selection.response !== response) {
    setSelection(undefined)
  }
  if (response?.availability !== 'ready' || !query) {
    return ranked
  }
  const inspection = <RankRejectedPairs response={response} />
  const { exploration, passageNeighborhoods, results } = response
  const hasGroups = usableExploration(exploration, results.length)
  const hasMap = usableNeighborhoods(passageNeighborhoods, results.length)
  if (!hasGroups && !hasMap) {
    const reason = response.exploration ? 'invalid-input' : response.explorationUnavailableReason
    return <>
      {reason && <p className="search-feedback exploration-unavailable" role="status">
        {t(`search.exploration.unavailable.${reason}`)}
      </p>}
      {inspection}
      {ranked}
    </>
  }
  const selectedView = selection?.response === response ? selection.view : 'results'
  return <Tabs className="exploration-views" keyboardActivation="manual" selectedKey={selectedView}
    onSelectionChange={key => setSelection(key === 'groups' || key === 'passages' ? { response, view: key } : undefined)}>
    <TabList className="exploration-view-list" aria-label={t('search.exploration.views')}>
      <Tab id="results" className="exploration-view">{t('search.exploration.results')}</Tab>
      {hasMap && <Tab id="passages" className="exploration-view">{t('search.exploration.neighborhood.title')}</Tab>}
      {hasGroups && <Tab id="groups" className="exploration-view">{t('search.exploration.groupedTitle')}</Tab>}
    </TabList>
    <TabPanel id="results" className="exploration-panel results-container" shouldForceMount hidden={selectedView !== 'results'}>
      {inspection}
      {ranked}
    </TabPanel>
    {hasMap && <TabPanel id="passages" className="exploration-panel">
      <PassageNeighborhood rows={passageNeighborhoods} results={results} query={query}
        renderSources={renderSources} />
    </TabPanel>}
    {hasGroups && <TabPanel id="groups" className="exploration-panel">
      <ConceptMap exploration={exploration} query={query} resultCount={results.length}
        indexedDocuments={response.indexedDocuments} renderSources={renderSources} layout="list" showUngrouped={false} />
    </TabPanel>}
  </Tabs>
}
