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
import { PassageNeighborhood } from './PassageNeighborhood'
import { usableNeighborhoods } from './types'
import './ExplorationViews.css'

export function ExplorationViews({ response, query, showQuery, reportUnavailable, onOpenMap, ranked, renderSource }: {
  response: ConceptualResponse | undefined
  query: string
  showQuery: boolean
  reportUnavailable: boolean
  onOpenMap: () => void
  ranked: ReactNode
  renderSource: (index: number) => ReactNode
}) {
  const { t } = useTranslation()
  const [view, setView] = useState<{ response: ConceptualResponse; showMap: boolean }>()
  if (view && view.response !== response) {
    setView(undefined)
  }
  if (response?.availability !== 'ready' || !query) {
    return ranked
  }
  if (!usableNeighborhoods(response.passageNeighborhoods, response.results.length)) {
    return <>
      {reportUnavailable && <p className="search-feedback" role="status">
        {t(response.results.length < 3 ? 'search.exploration.neighborhood.tooFew' : 'search.exploration.neighborhood.unavailable')}
      </p>}
      {ranked}
    </>
  }
  const openedMap = view?.response === response
  const showMap = openedMap && view.showMap
  return <Tabs className="exploration-views" keyboardActivation="manual" selectedKey={showMap ? 'passages' : 'results'}
    onSelectionChange={key => {
      if (key === 'passages') {
        onOpenMap()
      }
      setView({ response, showMap: key === 'passages' })
    }}>
    <TabList className="exploration-view-list" aria-label={t('search.exploration.views')}>
      <Tab id="results" className="exploration-view">{t('search.exploration.list')}</Tab>
      <Tab id="passages" className="exploration-view">{t('search.exploration.neighborhood.title')}</Tab>
    </TabList>
    <TabPanel id="results" className="exploration-panel results-container" shouldForceMount hidden={showMap}>
      {ranked}
    </TabPanel>
    <TabPanel id="passages" className="exploration-panel" shouldForceMount={openedMap} hidden={!showMap}>
      <PassageNeighborhood rows={response.passageNeighborhoods} results={response.results} query={showQuery ? query : undefined}
        renderSource={renderSource} />
    </TabPanel>
  </Tabs>
}
