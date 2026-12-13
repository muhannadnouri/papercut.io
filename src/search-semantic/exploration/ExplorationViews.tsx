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
import { usableExploration } from './types'

export function ExplorationViews({ response, query, ranked, renderSources }: {
  response: ConceptualResponse | undefined
  query: string
  ranked: ReactNode
  renderSources: (indices: number[]) => ReactNode
}) {
  const { t } = useTranslation()
  const [mappedResponse, setMappedResponse] = useState<ConceptualResponse>()
  if (mappedResponse && mappedResponse !== response) {
    setMappedResponse(undefined)
  }
  if (response?.availability !== 'ready' || !query) {
    return ranked
  }
  if (!usableExploration(response.exploration, response.results.length)) {
    const reason = response.exploration ? 'invalid-input' : response.explorationUnavailableReason
    return <>
      {reason && <p className="search-feedback exploration-unavailable" role="status">
        {t(`search.exploration.unavailable.${reason}`)}
      </p>}
      {ranked}
    </>
  }
  const isMap = mappedResponse === response
  return <Tabs className="exploration-views" keyboardActivation="manual" selectedKey={isMap ? 'map' : 'results'}
    onSelectionChange={key => setMappedResponse(key === 'map' ? response : undefined)}>
    <TabList className="exploration-view-list" aria-label={t('search.exploration.views')}>
      <Tab id="results" className="exploration-view">{t('search.exploration.results')}</Tab>
      <Tab id="map" className="exploration-view">{t('search.exploration.map')}</Tab>
    </TabList>
    <TabPanel id="results" className="exploration-panel results-container" shouldForceMount hidden={isMap}>{ranked}</TabPanel>
    <TabPanel id="map" className="exploration-panel">
      <ConceptMap exploration={response.exploration} query={query} resultCount={response.results.length}
        indexedDocuments={response.indexedDocuments} renderSources={renderSources} />
    </TabPanel>
  </Tabs>
}
