import { CONCEPTUAL_RESULT_LIMIT } from '../useConceptualSearch'

export function usableNeighborhoods(rows: number[][] | undefined, count: number, excluded: number[]): rows is number[][] {
  const validIndex = (index: number) => Number.isInteger(index) && index >= 0 && index < count
  if (!Array.isArray(excluded) || excluded.length > count || !excluded.every(validIndex)) {
    return false
  }
  const auxiliary = new Set(excluded)
  return count >= 3 && count <= CONCEPTUAL_RESULT_LIMIT && Array.isArray(rows) &&
    rows.length === count && rows.some(row => Array.isArray(row) && row.length > 0) &&
    rows.every((row, anchor) => Array.isArray(row) && row.length <= 5 &&
      (!auxiliary.has(anchor) || row.length === 0) &&
      new Set(row).size === row.length && row.every(index =>
      validIndex(index) && index !== anchor && !auxiliary.has(index)))
}
