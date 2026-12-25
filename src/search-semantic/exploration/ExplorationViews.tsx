import {
  type ReactNode,
  useLayoutEffect,
  useRef,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { ConceptualResponse } from '../useConceptualSearch'
import { PassageNeighborhood } from './PassageNeighborhood'
import type { ExplorationViewController } from './useExplorationView'

export function ExplorationViews({ response, query, scopeActive, exploration, ranked, renderSource }: {
  response: ConceptualResponse | undefined
  query: string
  scopeActive: boolean
  exploration?: ExplorationViewController
  ranked: ReactNode
  renderSource: (index: number) => ReactNode
}) {
  const { t } = useTranslation()
  const list = useRef<HTMLDivElement>(null)
  const restoreListFocus = useRef(false)
  const isMap = exploration?.showMap
  useLayoutEffect(() => {
    if (!isMap && restoreListFocus.current) {
      restoreListFocus.current = false
      const first = list.current?.querySelector<HTMLButtonElement>('[data-search-opener="primary"]')
      const target = first && !first.disabled ? first : list.current
      target?.focus({ preventScroll: true })
      target?.scrollIntoView?.({ block: 'start' })
    }
  }, [isMap])
  if (response?.availability !== 'ready' || !query || !exploration) {
    return ranked
  }
  const { map, showMap, position, saveView } = exploration
  if (!map) {
    return <>
      {(exploration.usedMap || (scopeActive && response.results.length > 0)) && <p className="search-feedback" role="status">
        {t(response.results.length < 3 ? 'search.exploration.neighborhood.tooFew' : 'search.exploration.neighborhood.unavailable')}
      </p>}
      {ranked}
    </>
  }
  return <>
    <div ref={list} className="results-container exploration-ranked" tabIndex={-1} hidden={showMap}>{ranked}</div>
    {exploration.mapOpened && <div hidden={!showMap}>
      <PassageNeighborhood rows={map.rows} excluded={map.excluded} results={response.results}
        position={position} onPositionChange={next => saveView({
          showMap,
          position: next,
        })} onBackToList={() => {
          restoreListFocus.current = true
          saveView({
            showMap: false,
            position,
          })
        }} renderSource={renderSource} />
    </div>}
  </>
}
