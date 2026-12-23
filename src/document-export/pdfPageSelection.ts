/** Share input parsing between page review and export. Preserve the original
 * numeral script in document text, labels and OCR evidence. */
export function normalizePageDigits(value: string) {
  return value.replace(/[٠-٩۰-۹]/g, digit => String(digit.charCodeAt(0) - (digit <= '٩' ? 0x660 : 0x6f0)))
}

export function parseReadingCopyPages(value: string, pageCount: number): number[] | undefined {
  if (!Number.isSafeInteger(pageCount) || pageCount < 1 || pageCount > 2000) {
    return undefined
  }
  const selected = new Set<number>()
  const normalized = normalizePageDigits(value)
  for (const part of normalized.split(/[,،]/)) {
    const match = part.trim().match(/^(\d+)(?:\s*[-–]\s*(\d+))?$/)
    if (!match) {
      return undefined
    }
    const first = Number(match[1])
    const last = Number(match[2] ?? match[1])
    if (first < 1 || first > last || last > pageCount || !Number.isSafeInteger(last)) {
      return undefined
    }
    for (let page = first; page <= last; page++) {
      selected.add(page)
    }
  }
  return [...selected].sort((a, b) => a - b)
}
