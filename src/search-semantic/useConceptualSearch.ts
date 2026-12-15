import {
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import {
  invoke,
  isTauri,
} from '@tauri-apps/api/core'
import type { DocumentInfo } from '../types/search'
import type { SubmittedSearch } from '../hooks/useSearch'
import type {
  ExplorationMap,
  ExplorationUnavailableReason,
  RankRejectedPair,
} from './exploration/types'
import type { SemanticSearchController } from './useSemanticSearch'

export const CONCEPTUAL_RESULT_LIMIT = 50

export interface SourceContext {
  sectionIndex: number
  pageIndex: number | null
  sectionTitle: string | null
  byteStart: number
  byteEnd: number
  text: string
}
export interface ConceptualResult extends SourceContext {
  documentId: string
  url: string
  title: string
  format: string
  score: number
  provenance: 'conceptual'
  context: SourceContext[]
}
export interface ConceptualResponse {
  availability: 'missing-index' | 'incompatible-index' | 'partial' | 'ready'
  results: ConceptualResult[]
  indexedDocuments: number
  eligibleDocuments: number
  scannedPassages: number
  passageNeighborhoods?: number[][]
  exploration?: ExplorationMap
  explorationUnavailableReason?: ExplorationUnavailableReason
  explorationRankRejectedPairs?: RankRejectedPair[]
}
export type ConceptualState = {
  phase: 'loading' | 'ready' | 'fallback'
  reason?: 'unavailable' | 'preparing' | 'missing-index' | 'incompatible-index' | 'partial' | 'failed'
  response?: ConceptualResponse
} | null

/** Independent opt-in channel: never delays lexical results or reinterprets their counts.
 * Request identity hides old results immediately; cleanup rejects late IPC completion. */
export function useConceptualSearch({ semantic, submittedSearch, library }: {
  semantic: SemanticSearchController
  submittedSearch: SubmittedSearch | null
  library: DocumentInfo[]
}): ConceptualState {
  const { enabled, format, provider, busy, index } = semantic
  // Index/library snapshots invalidate results after explicit jobs and source mutations.
  const key = useMemo(() => ({
    submittedSearch,
    library,
    index,
    enabled,
    busy,
    active: !!provider?.compiled && provider.activeFormat === format,
  }), [submittedSearch, library, index, enabled, format, provider?.compiled, provider?.activeFormat, busy])
  const [state, setState] = useState<{ key: typeof key;
    value: ConceptualState } | null>(null)
  const running = useRef(false)
  const latest = useRef<(() => void) | null>(null)
  useEffect(() => {
    const submission = key.submittedSearch
    if (!key.enabled || !submission || !isTauri() || !key.active || key.busy) {
      return
    }
    let closed = false
    // Native queries share one slot; coalesce replacements until the running IPC settles.
    const run = () => {
      latest.current = null
      running.current = true
      // A microtask lets StrictMode retire its first effect before reserving a native query slot.
      void Promise.resolve().then(() => {
        if (closed) {
          return
        }
        return invoke<ConceptualResponse>('search_semantic_query', {
          request: {
            query: submission.unquotedText,
            exactPhrases: submission.exactPhrases,
            documentUrls: submission.documentUrls,
            limit: CONCEPTUAL_RESULT_LIMIT,
          },
        })
      }).then((response) => {
        if (closed || !response) {
          return
        }
        // Partial coverage uses lexical fallback rather than hiding unindexed library sources.
        setState({
          key,
          value: response.availability === 'ready'
            ? {
              phase: 'ready',
              response,
            }
            : {
              phase: 'fallback',
              reason: response.availability,
              response,
            },
        })
      }).catch(() => {
        if (!closed) {
          setState({
            key,
            value: {
              phase: 'fallback',
              reason: 'failed',
            },
          })
        }
      }).finally(() => {
        running.current = false
        latest.current?.()
      })
    }
    latest.current = run
    if (!running.current) {
      run()
    }
    return () => {
      closed = true
      if (latest.current === run) {
        latest.current = null
      }
    }
  }, [key])

  if (!key.enabled || !key.submittedSearch) {
    return null
  }
  if (!isTauri() || !key.active) {
    return {
      phase: 'fallback',
      reason: 'unavailable',
    }
  }
  if (key.busy) {
    return {
      phase: 'fallback',
      reason: 'preparing',
    }
  }
  return state?.key === key ? state.value : { phase: 'loading' }
}
