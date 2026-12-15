import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { ConceptualResponse } from '../useConceptualSearch'

export function RankRejectedPairs({ response }: { response: ConceptualResponse }) {
  const { t } = useTranslation()
  const [inspectedResponse, setInspectedResponse] = useState<ConceptualResponse>()
  if (inspectedResponse && inspectedResponse !== response) {
    setInspectedResponse(undefined)
  }
  const raw = response.explorationRankRejectedPairs
  const pairs = Array.isArray(raw) ? raw.filter(pair => Array.isArray(pair) && pair.length === 2 &&
    pair[0] < pair[1] && pair.every(index => Number.isInteger(index) && index >= 0 &&
      index < response.results.length)) : []
  if (!pairs.length) {
    return null
  }
  const open = inspectedResponse === response
  return <details className="result-explore exploration-rank-inspection" open={open}
    onToggle={event => setInspectedResponse(event.currentTarget.open ? response : undefined)}>
    <summary>{t('search.exploration.rankInspection.title')}</summary>
    {open && <div className="result-evidence-content">
      <p className="conceptual-context-help">{t('search.exploration.rankInspection.description')}</p>
      <ul className="exploration-rank-pairs">
        {pairs.map(pair => <li className="exploration-rank-pair" key={pair.join('-')}>
          {pair.map(index => <div key={index}>
            <p><strong>{t('search.exploration.rankInspection.rank', { rank: index + 1 })}</strong>
              {' · '}<bdi>{response.results[index].title}</bdi></p>
            <p dir="auto">{response.results[index].text}</p>
          </div>)}
        </li>)}
      </ul>
    </div>}
  </details>
}
