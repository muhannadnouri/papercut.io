import type { ReactNode } from 'react'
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
import type { ExplorationViewController } from './useExplorationView'
import './ExplorationViews.css'

export function ExplorationViews({ response, query, showQuery, scopeActive, exploration, ranked, renderSource }: {
  response: ConceptualResponse | undefined
  query: string
  showQuery: boolean
  scopeActive: boolean
  exploration?: ExplorationViewController
  ranked: ReactNode
  renderSource: (index: number) => ReactNode
}) {
  const { t } = useTranslation()
  if (response?.availability !== 'ready' || !query || !exploration) {
    return ranked
  }
  const excluded = response.passageMapExcluded ?? []
  const rows = response.passageNeighborhoods
  if (!usableNeighborhoods(rows, response.results.length, excluded)) {
    return <>
      {(exploration.usedMap || (scopeActive && response.results.length > 0)) && <p className="search-feedback" role="status">
        {t(response.results.length < 3 ? 'search.exploration.neighborhood.tooFew' : 'search.exploration.neighborhood.unavailable')}
      </p>}
      {ranked}
    </>
  }
  const { view, saveView } = exploration
  const showMap = view?.showMap ?? false
  const auxiliary = new Set(excluded)
  const center = auxiliary.has(0) ? rows.findIndex(row => row.length > 0) : 0
  const position = view?.position ?? {
    trail: [center],
    selected: center,
  }
  return <Tabs className="exploration-views" keyboardActivation="manual" selectedKey={showMap ? 'passages' : 'results'}
    onSelectionChange={key => saveView({
      position,
      showMap: key === 'passages',
    })}>
    <TabList className="exploration-view-list" aria-label={t('search.exploration.views')}>
      <Tab id="results" className="exploration-view">{t('search.exploration.list')}</Tab>
      <Tab id="passages" className="exploration-view">{t('search.exploration.neighborhood.title')}</Tab>
    </TabList>
    <TabPanel id="results" className="exploration-panel results-container" shouldForceMount hidden={showMap}>
      {ranked}
    </TabPanel>
    <TabPanel id="passages" className="exploration-panel" shouldForceMount={!!view} hidden={!showMap}>
      <PassageNeighborhood rows={rows} excluded={auxiliary} results={response.results} query={showQuery ? query : undefined}
        position={position} onPositionChange={next => saveView({
          showMap,
          position: next,
        })} renderSource={renderSource} />
    </TabPanel>
  </Tabs>
}
