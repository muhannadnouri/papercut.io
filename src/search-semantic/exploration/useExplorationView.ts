import { useState } from 'react'
import type {
  ConceptualResponse,
  ConceptualState,
} from '../useConceptualSearch'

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

  return {
    view: saved && saved.response === response ? saved.view : undefined,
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
