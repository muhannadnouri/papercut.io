import {
  Fragment,
  useId,
  useRef,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'
import { Button } from 'react-aria-components'
import type { ConceptualResult } from '../useConceptualSearch'
import type { PassageMapPosition } from './useExplorationView'
import './PassageNeighborhood.css'

const slotsByCount: Record<number, number[][]> = {
  1: [[1, 1], [1, 3]],
  2: [[1, 2], [2, 1], [2, 3]],
  3: [[2, 2], [1, 2], [3, 1], [3, 3]],
  4: [[2, 2], [1, 1], [1, 3], [3, 1], [3, 3]],
  5: [[2, 2], [1, 1], [1, 3], [2, 1], [2, 3], [3, 2]],
}

export function PassageNeighborhood({ rows, excluded, results, position: { trail, selected }, onPositionChange, onBackToList, renderSource }: {
  rows: number[][]
  excluded: ReadonlySet<number>
  results: ConceptualResult[]
  position: PassageMapPosition
  onPositionChange: (position: PassageMapPosition) => void
  onBackToList: () => void
  renderSource: (index: number) => ReactNode
}) {
  const { t } = useTranslation()
  const selector = useRef<HTMLSelectElement>(null)
  const previewHeading = useRef<HTMLHeadingElement>(null)
  const evidence = useId()
  const anchor = trail[trail.length - 1]
  const neighbors = rows[anchor]
  const slots = slotsByCount[neighbors.length]
  const rowCount = Math.min(neighbors.length, 3)
  const nodes = [anchor, ...neighbors]
  const recenter = (index: number, fromPicker = false) => {
    const previous = trail.indexOf(index)
    onPositionChange({
      trail: fromPicker ? [index] : previous >= 0 ? trail.slice(0, previous + 1) : [...trail, index],
      selected: index,
    })
  }
  const select = (index: number) => {
    if (index !== selected) {
      onPositionChange({
        trail,
        selected: index,
      })
    }
  }
  const rank = (index: number) => t('search.exploration.neighborhood.rank', { rank: index + 1 })
  const nodeLabel = (index: number) => index === anchor
    ? `${t('search.exploration.neighborhood.centered')} · ${rank(index)}` : rank(index)
  const visibleTrail = trail.length > 5 ? [trail[0], ...trail.slice(-4)] : trail

  return <section className="passage-neighborhood" aria-label={t('search.exploration.neighborhood.title')}>
    <div className="passage-neighborhood-overview">
      <label className="passage-neighborhood-picker">
        <span>{t('search.exploration.neighborhood.center')}</span>
        <select ref={selector} value={anchor} onChange={event => recenter(Number(event.currentTarget.value), true)}>
          {results.map((result, index) => !excluded.has(index) &&
            <option key={result.documentId} value={index} dir="auto">
              {rank(index)} · {neighbors.length === 0 && rows[index].length > 0 &&
                `${t('search.exploration.neighborhood.hasConnections')} · `}{result.title}
            </option>)}
        </select>
      </label>
      {trail.length > 1 && <nav className="passage-neighborhood-trail" aria-label={t('search.exploration.neighborhood.trail')}>
        <ol>
          {visibleTrail.map((index, position) => <li key={index}>
            {index === anchor
              ? <span aria-current="step">{rank(index)}</span>
              : <Button type="button" aria-label={`${rank(index)} · ${results[index].title}`}
                onPress={() => {
                  recenter(index)
                  selector.current?.focus()
                }}>{rank(index)}</Button>}
            {position < visibleTrail.length - 1 && <span aria-hidden="true">{position === 0 && trail.length > 5 ? '…' : '›'}</span>}
          </li>)}
        </ol>
      </nav>}
      {neighbors.length > 0
        ? <>
          <p className="passage-neighborhood-caption">{t('search.exploration.neighborhood.similar')}</p>
          <div className="passage-neighborhood-graph" data-rows={rowCount} role="group"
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
              return <div key={index} className="passage-neighborhood-slot" style={{ gridArea: `${row} / ${column}` }}>
                <Button className="passage-neighborhood-node" data-anchor={index === anchor || undefined}
                  aria-controls={evidence} aria-label={`${nodeLabel(index)} · ${results[index].title}`}
                  aria-pressed={selected === index} onPress={() => select(index)}>
                  <small>{nodeLabel(index)}</small>
                  <span dir="auto">{results[index].title}</span>
                </Button>
                <span className="passage-neighborhood-marker" aria-hidden="true"
                  data-anchor={index === anchor || undefined} data-selected={selected === index || undefined}>
                  {t('search.results.count', { count: index + 1 })}
                </span>
              </div>
            })}
          </div>
          <ul className="passage-neighborhood-list">
            {nodes.map(index => <li key={index}>
              <Button aria-controls={evidence} aria-pressed={selected === index}
                onPress={() => select(index)}>
                <small>{nodeLabel(index)}</small>
                <span dir="auto">{results[index].title}</span>
              </Button>
              {index === selected && <Button className="result-evidence-action passage-neighborhood-jump" aria-controls={evidence}
                onPress={() => {
                  previewHeading.current?.focus({ preventScroll: true })
                  previewHeading.current?.scrollIntoView({ block: 'start' })
                }}>{t('search.exploration.neighborhood.jumpToPreview')}</Button>}
            </li>)}
          </ul>
        </>
        : <div className="passage-neighborhood-empty">
          <p role="status">{t('search.exploration.neighborhood.empty')}</p>
          <Button className="result-evidence-action" onPress={onBackToList}>{t('search.exploration.neighborhood.backToList')}</Button>
        </div>}
    </div>
    <section id={evidence} className="passage-neighborhood-evidence" aria-labelledby={`${evidence}-heading`}>
      <h3 id={`${evidence}-heading`} ref={previewHeading} tabIndex={-1} className="passage-neighborhood-evidence-heading">
        {t('search.exploration.neighborhood.evidence')}
      </h3>
      <p className="passage-neighborhood-selection" role="status" dir="auto">
        {rank(selected)} · {results[selected].title}
      </p>
      <Fragment key={selected}>{renderSource(selected)}</Fragment>
      {selected !== anchor && <Button className="result-evidence-action passage-neighborhood-recenter"
        onPress={() => {
          recenter(selected)
          selector.current?.focus()
        }}>
        {t('search.exploration.neighborhood.recenter')}
      </Button>}
    </section>
  </section>
}
