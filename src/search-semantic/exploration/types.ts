import { CONCEPTUAL_RESULT_LIMIT } from '../useConceptualSearch'

export function usableNeighborhoods(rows: number[][] | undefined, count: number): rows is number[][] {
  return count >= 3 && count <= CONCEPTUAL_RESULT_LIMIT && Array.isArray(rows) &&
    rows.length === count && rows.some(row => Array.isArray(row) && row.length > 0) &&
    rows.every((row, anchor) => Array.isArray(row) && row.length <= 5 &&
      new Set(row).size === row.length && row.every(index =>
      Number.isInteger(index) && index >= 0 && index < count && index !== anchor))
}
