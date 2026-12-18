import { useState } from 'react'
import type {
  ConceptualResponse,
  ConceptualState,
} from '../useConceptualSearch'
import { usableNeighborhoods } from './types'

export interface PassageMapPosition {
  trail: number[]
  selected: number
}

interface ExplorationView {
  showMap: boolean
  position: PassageMapPosition
}

/** Keep the view above the reader transition. Ranks belong only to their ready response. */
export function useExplorationView(state: ConceptualState) {
  const response = state?.phase === 'ready' ? state.response : undefined
  const [saved, setSaved] = useState<{
    response: ConceptualResponse
    view: ExplorationView
  }>()
  const [usedMap, setUsedMap] = useState(false)
  if (saved && saved.response !== response) {
    setSaved(undefined)
  }

  const rows = response?.passageNeighborhoods
  const excluded = response?.passageMapExcluded ?? []
  const view = saved?.response === response ? saved?.view : undefined
  const map = response?.availability === 'ready' && usableNeighborhoods(rows, response.results.length, excluded)
    ? {
      rows,
      excluded: new Set(excluded),
    } : undefined
  const center = map?.excluded.has(0) ? map.rows.findIndex(row => row.length > 0) : 0
  const position = view?.position ?? {
    trail: [center],
    selected: center,
  }

  return {
    map,
    showMap: view?.showMap ?? false,
    mapOpened: !!view,
    position,
    usedMap,
    saveView(next: ExplorationView) {
      if (response) {
        setSaved({
          response,
          view: next,
        })
        if (next.showMap && !usedMap) {
          setUsedMap(true)
        }
      }
    },
  }
}

export type ExplorationViewController = ReturnType<typeof useExplorationView>
