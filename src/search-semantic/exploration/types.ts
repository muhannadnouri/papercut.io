import { CONCEPTUAL_RESULT_LIMIT } from '../useConceptualSearch'

interface PairQueryTerm {
  term: string;
  matches: [boolean, boolean];
  shared?: { status: 'eligible' | 'filtered-word' | 'outside-evidence' } |
  { status: 'too-common'; documents: number };
}

export type RankRejectedPair = [number, number] | {
  resultIndices: [number, number];
  check: { status: 'no-shared-term' | 'no-label' | 'label-not-checked' } |
  { status: 'passes' | 'group-limit'; label: string };
  queryTerms?: PairQueryTerm[];
}

export interface ConceptGroup {
  id: number
  label: string
  resultIndices: number[]
}

export interface ExplorationMap {
  groups: ConceptGroup[]
  ungroupedResultIndices: number[]
}

export type ExplorationUnavailableReason =
  | 'too-few-results'
  | 'time-budget'
  | 'invalid-input'
  | 'no-distinct-groups'
  | 'no-reciprocal-pairs'
  | 'no-rank-eligible-pairs'
  | 'no-shared-query-term'
  | 'no-query-evidence'
  | 'insufficient-labeled-groups'

export function usableNeighborhoods(rows: number[][] | undefined, count: number): rows is number[][] {
  return count >= 3 && count <= CONCEPTUAL_RESULT_LIMIT && Array.isArray(rows) &&
    rows.length === count && rows.some(row => Array.isArray(row) && row.length > 0) &&
    rows.every((row, anchor) => Array.isArray(row) && row.length <= 5 &&
      new Set(row).size === row.length && row.every(index =>
      Number.isInteger(index) && index >= 0 && index < count && index !== anchor))
}

/** Show topics only if the IPC references form a partition of these ranked results. */
export function usableExploration(map: ExplorationMap | undefined, count: number): map is ExplorationMap {
  if (!map || count < 4 || count > CONCEPTUAL_RESULT_LIMIT || !Array.isArray(map.groups) ||
    map.groups.length < 1 || map.groups.length > 6 || !Array.isArray(map.ungroupedResultIndices)) {
    return false
  }
  const seen = new Set<number>()
  const claim = (indices: number[]) => indices.length <= count && indices.every((index, position) => {
    if (!Number.isInteger(index) || index < 0 || index >= count || seen.has(index) ||
      (position > 0 && indices[position - 1] >= index)) {
      return false
    }
    seen.add(index)
    return true
  })
  let previous = -1
  for (const group of map.groups) {
    if (!group || typeof group.label !== 'string' || !group.label.trim() ||
      !Array.isArray(group.resultIndices) || group.resultIndices.length < 2 ||
      group.id !== group.resultIndices[0] || group.id <= previous || !claim(group.resultIndices)) {
      return false
    }
    previous = group.id
  }
  return claim(map.ungroupedResultIndices) && seen.size === count
}
