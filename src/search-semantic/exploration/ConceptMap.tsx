import {
  Fragment,
  useId,
  useState,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from 'react-aria-components'
import { CONCEPTUAL_RESULT_LIMIT } from '../useConceptualSearch'
import type { ExplorationMap } from './types'
import './ConceptMap.css'

// Slot order is row-major and the columns follow the interface direction.
const slotsByCount: Record<number, number[]> = {
  1: [2],
  2: [2, 3],
  3: [0, 1, 4],
  4: [0, 1, 4, 5],
  5: [0, 1, 2, 3, 4],
  6: [0, 1, 2, 3, 4, 5],
}

export function ConceptMap({ exploration, query, resultCount, indexedDocuments, renderSources, layout = 'map', showUngrouped = true }: {
  exploration: ExplorationMap
  query: string
  resultCount: number
  indexedDocuments: number
  renderSources: (indices: number[]) => ReactNode
  layout?: 'map' | 'list'
  showUngrouped?: boolean
}) {
  const { t } = useTranslation()
  const sourceId = useId()
  const titleId = useId()
  const [selected, setSelected] = useState<number | 'other' | null>(layout === 'list' ? null : exploration.groups[0].id)
  const group = exploration.groups.find(candidate => candidate.id === selected)
  const activeLabel = group?.label ?? t('search.exploration.other')
  const sources = group?.resultIndices ?? exploration.ungroupedResultIndices
  const slots = slotsByCount[exploration.groups.length]
  // Give a long submitted query the full row so it can wrap without stretching every topic.
  const stacked = layout === 'list' || Array.from(query).length > 160
  const label = layout === 'map' ? t('search.exploration.title') : t('search.exploration.groupedTitle')

  return <section className="concept-map" data-layout={layout} aria-label={label}>
    <div className="concept-map-body">
      <div className="concept-map-overview">
        <div className="concept-map-graph" data-stacked={stacked || undefined}
          role="group" aria-label={t('search.exploration.topics')}>
          {layout === 'map' && <svg className="concept-map-edges" viewBox="0 0 6 6" preserveAspectRatio="none"
            aria-hidden="true" focusable="false">
            {slots.map(slot => <line key={slot} x1="3" y1="3" x2={slot % 2 === 0 ? 1 : 5}
              y2={Math.floor(slot / 2) * 2 + 1} vectorEffect="non-scaling-stroke" />)}
          </svg>}
          <p className="concept-map-query" dir="auto">{query}</p>
          {exploration.groups.map((topic, index) => <Button key={topic.id} className="concept-map-topic"
            data-slot={slots[index]} aria-controls={sourceId} aria-pressed={selected === topic.id}
            onPress={() => setSelected(topic.id)}>
            <span dir="auto">{topic.label}</span>
            <small>{t('search.conceptual.shown', { count: topic.resultIndices.length })}</small>
          </Button>)}
        </div>
        {showUngrouped && exploration.ungroupedResultIndices.length > 0 && <Button className="concept-map-topic concept-map-other"
          aria-controls={sourceId} aria-pressed={selected === 'other'} onPress={() => setSelected('other')}>
          <span>{t('search.exploration.other')}</span>
          <small>{t('search.conceptual.shown', { count: exploration.ungroupedResultIndices.length })}</small>
        </Button>}
        <p className="concept-map-coverage">
          {t('search.exploration.coverage', {
            returned: resultCount,
            indexed: indexedDocuments,
          })}
          {' · '}{t('search.exploration.topicCount', { count: exploration.groups.length })}
        </p>
        {resultCount === CONCEPTUAL_RESULT_LIMIT && <p className="concept-map-coverage">{t('search.exploration.limit', { limit: CONCEPTUAL_RESULT_LIMIT })}</p>}
      </div>
      <section className="concept-map-sources results-container" id={sourceId} aria-labelledby={titleId}>
        <div aria-live="polite" aria-atomic="true">
          {selected === null
            ? <p id={titleId} className="search-feedback">{t('search.exploration.selectTopic')}</p>
            : <div className="result-group-heading">
              <h3 id={titleId} dir="auto">{activeLabel}</h3>
              <span>{t('search.conceptual.shown', { count: sources.length })}</span>
            </div>}
        </div>
        {selected !== null && <Fragment key={selected}>{renderSources(sources)}</Fragment>}
      </section>
    </div>
  </section>
}
