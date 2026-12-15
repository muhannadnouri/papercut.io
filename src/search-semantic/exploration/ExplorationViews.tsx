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
import { RankRejectedPairs } from './RankRejectedPairs'
import { usableExploration } from './types'

export function ExplorationViews({ response, query, ranked, renderSources }: {
  response: ConceptualResponse | undefined
  query: string
  ranked: ReactNode
  renderSources: (indices: number[]) => ReactNode
}) {
  const { t } = useTranslation()
  const [groupedResponse, setGroupedResponse] = useState<ConceptualResponse>()
  if (groupedResponse && groupedResponse !== response) {
    setGroupedResponse(undefined)
  }
  if (response?.availability !== 'ready' || !query) {
    return ranked
  }
  const inspection = <RankRejectedPairs response={response} />
  if (!usableExploration(response.exploration, response.results.length)) {
    const reason = response.exploration ? 'invalid-input' : response.explorationUnavailableReason
    return <>
      {reason && <p className="search-feedback exploration-unavailable" role="status">
        {t(`search.exploration.unavailable.${reason}`)}
      </p>}
      {inspection}
      {ranked}
    </>
  }
  const isGrouped = groupedResponse === response
  return <Tabs className="exploration-views" keyboardActivation="manual" selectedKey={isGrouped ? 'groups' : 'results'}
    onSelectionChange={key => setGroupedResponse(key === 'groups' ? response : undefined)}>
    <TabList className="exploration-view-list" aria-label={t('search.exploration.views')}>
      <Tab id="results" className="exploration-view">{t('search.exploration.results')}</Tab>
      <Tab id="groups" className="exploration-view">{t('search.exploration.groupedTitle')}</Tab>
    </TabList>
    <TabPanel id="results" className="exploration-panel results-container" shouldForceMount hidden={isGrouped}>
      {inspection}
      {ranked}
    </TabPanel>
    <TabPanel id="groups" className="exploration-panel">
      <ConceptMap exploration={response.exploration} query={query} resultCount={response.results.length}
        indexedDocuments={response.indexedDocuments} renderSources={renderSources} layout="list" showUngrouped={false} />
    </TabPanel>
  </Tabs>
}
