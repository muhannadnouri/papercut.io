import {
  Fragment,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from 'react-aria-components'
import type { ConceptualResult } from '../useConceptualSearch'
import './PassageNeighborhood.css'

const slotsByCount: Record<number, number[][]> = {
  1: [[1, 1], [1, 3]],
  2: [[1, 2], [2, 1], [2, 3]],
  3: [[2, 2], [1, 2], [3, 1], [3, 3]],
  4: [[2, 2], [1, 1], [1, 3], [3, 1], [3, 3]],
  5: [[2, 2], [1, 1], [1, 3], [2, 1], [2, 3], [3, 2]],
}

export function PassageNeighborhood({ rows, results, query, renderSources }: {
  rows: number[][]
  results: ConceptualResult[]
  query: string
  renderSources: (indices: number[]) => ReactNode
}) {
  const { t } = useTranslation()
  const [anchor, setAnchor] = useState(0)
  const [selected, setSelected] = useState(0)
  const selector = useRef<HTMLSelectElement>(null)
  const evidence = useId()
  const neighbors = rows[anchor]
  const slots = slotsByCount[neighbors.length]
  const rowCount = Math.min(neighbors.length, 3)
  const nodes = [anchor, ...neighbors]
  const recenter = (index: number) => {
    setAnchor(index)
    setSelected(index)
  }
  const rank = (index: number) => t('search.exploration.rankInspection.rank', { rank: index + 1 })

  return <section className="passage-neighborhood" aria-label={t('search.exploration.neighborhood.title')}>
    <div className="passage-neighborhood-overview">
      <p className="passage-neighborhood-query" dir="auto">{query}</p>
      <label className="passage-neighborhood-picker">
        <span>{t('search.exploration.neighborhood.center')}</span>
        <select ref={selector} value={anchor} onChange={event => recenter(Number(event.currentTarget.value))}>
          {results.map((result, index) =>
            <option key={result.documentId} value={index} dir="auto">{rank(index)} · {result.title}</option>)}
        </select>
      </label>
      {neighbors.length > 0
        ? <div className="passage-neighborhood-graph" data-rows={rowCount} role="group"
          aria-label={t('search.exploration.neighborhood.similar')}>
          <svg className="passage-neighborhood-links" viewBox={`0 0 6 ${rowCount * 2}`} preserveAspectRatio="none"
            aria-hidden="true" focusable="false">
            {neighbors.map((index, position) => {
              const [centerRow, centerColumn] = slots[0]
              const [row, column] = slots[position + 1]
              return <line key={index} x1={centerColumn * 2 - 1} y1={centerRow * 2 - 1} x2={column * 2 - 1} y2={row * 2 - 1}
                vectorEffect="non-scaling-stroke" />
            })}
          </svg>
          {nodes.map((index, position) => {
            const [row, column] = slots[position]
            return <Button key={index} className="passage-neighborhood-node" data-anchor={index === anchor || undefined}
              style={{ gridArea: `${row} / ${column}` }} aria-controls={evidence}
              aria-label={`${rank(index)} · ${results[index].title}`}
              aria-pressed={selected === index} onPress={() => setSelected(index)}>
              <small>{rank(index)}</small>
              <span dir="auto">{results[index].title}</span>
            </Button>
          })}
        </div>
        : <p className="search-feedback" role="status">{t('search.exploration.neighborhood.empty')}</p>}
      {neighbors.length > 0 && <p className="passage-neighborhood-caption">
        {t('search.exploration.neighborhood.similar')}
      </p>}
    </div>
    <section id={evidence} className="passage-neighborhood-evidence results-container"
      aria-label={t('search.exploration.neighborhood.evidence')}>
      <p className="passage-neighborhood-selection" role="status" dir="auto">
        {rank(selected)} · {results[selected].title}
      </p>
      {selected !== anchor && <Button className="result-evidence-action passage-neighborhood-recenter"
        onPress={() => {
          recenter(selected)
          selector.current?.focus()
        }}>
        {t('search.exploration.neighborhood.recenter')}
      </Button>}
      <Fragment key={selected}>{renderSources([selected])}</Fragment>
    </section>
  </section>
}
