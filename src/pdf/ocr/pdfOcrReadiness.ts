import type {
  TextContent,
  TextItem,
} from 'pdfjs-dist/types/src/display/api'

const MINIMUM_CHARACTERS = 32
const MINIMUM_WORDS = 4
const MINIMUM_ALPHANUMERIC_RATIO = 0.5
const MAXIMUM_REPLACEMENT_RATIO = 0.1

interface PdfImageOperations {
  paintImageMaskXObject: number
  paintImageMaskXObjectGroup: number
  paintImageMaskXObjectRepeat: number
  paintImageXObject: number
  paintImageXObjectRepeat: number
  paintInlineImageXObject: number
  paintInlineImageXObjectGroup: number
}

export type FinalizedPdfTextStatus = 'ready' | 'recognition-available' | 'recognition-required'

/** Keep searchable hybrids usable while retaining an optional OCR entry point. */
export function finalizedPdfTextStatus(
  hasUsableText: boolean,
  hasRecognitionCandidate: boolean,
): FinalizedPdfTextStatus {
  if (!hasUsableText) {
    return 'recognition-required'
  }
  return hasRecognitionCandidate ? 'recognition-available' : 'ready'
}

/** Treat sparse or damaged extraction as usable only when it resembles prose. */
export function hasUsableNativePdfText(content: TextContent): boolean {
  const text = content.items
    .filter((item): item is TextItem => 'str' in item)
    .map((item) => item.str)
    .join(' ')
  return hasUsablePdfText(text)
}

/** Apply the import readiness threshold to already-rendered PDF.js text. */
export function hasUsablePdfText(text: string): boolean {
  const characters = Array.from(text).filter((character) => !/\s/u.test(character))
  if (characters.length < MINIMUM_CHARACTERS) {
    return false
  }

  const words = text.trim().split(/\s+/u)
  if (words.length < MINIMUM_WORDS) {
    return false
  }

  const alphanumeric = characters.filter((character) => /[\p{L}\p{N}]/u.test(character)).length
  const replacements = characters.filter((character) => character === '\uFFFD').length
  return alphanumeric / characters.length >= MINIMUM_ALPHANUMERIC_RATIO
    && replacements / characters.length <= MAXIMUM_REPLACEMENT_RATIO
}

/** Distinguish an image-backed missing-text page from an intentional blank page. */
export function hasPdfPageImages(fnArray: number[], operations: PdfImageOperations): boolean {
  return fnArray.some((operation) =>
    operation === operations.paintImageMaskXObject
    || operation === operations.paintImageMaskXObjectGroup
    || operation === operations.paintImageMaskXObjectRepeat
    || operation === operations.paintImageXObject
    || operation === operations.paintImageXObjectRepeat
    || operation === operations.paintInlineImageXObject
    || operation === operations.paintInlineImageXObjectGroup)
}

/** Painted image bounds in the same viewport coordinates as page text.
 * An empty list means no meaningful images. Null means we need the source preview. */
export function pdfImageRegions(
  list: { fnArray: number[];
    argsArray: unknown[] },
  ops: PdfImageOperations & Record<'save' | 'restore' | 'transform' | 'paintFormXObjectBegin' | 'paintFormXObjectEnd', number>,
  transform: (a: number[], b: number[]) => number[],
  viewport: { transform: number[];
    width: number;
    height: number },
): Array<[number, number, number, number]> | null {
  let matrix = viewport.transform
  const stack: number[][] = []
  const regions: Array<[number, number, number, number]> = []
  const apply = (value: unknown) => {
    if (Array.isArray(value) && value.length === 6 && value.every(Number.isFinite)) {
      matrix = transform(matrix, value)
      return matrix.every(Number.isFinite)
    }
    return false
  }
  for (const [index, op] of list.fnArray.entries()) {
    const args = list.argsArray[index]
    if (op === ops.save || op === ops.paintFormXObjectBegin) {
      stack.push(matrix)
      if (op === ops.paintFormXObjectBegin && Array.isArray(args) && args[0] != null && !apply(args[0])) {
        return null
      }
    } else if (op === ops.restore || op === ops.paintFormXObjectEnd) {
      matrix = stack.pop() ?? viewport.transform
    } else if (op === ops.transform) {
      if (!apply(args)) {
        return null
      }
    } else if (op === ops.paintImageMaskXObjectGroup || op === ops.paintImageMaskXObjectRepeat ||
      op === ops.paintImageXObjectRepeat || op === ops.paintInlineImageXObjectGroup) {
      return null
    } else if (op === ops.paintImageXObject || op === ops.paintInlineImageXObject || op === ops.paintImageMaskXObject) {
      const [a, b, c, d, x, y] = matrix
      const x0 = Math.max(0, Math.min(x, x + a, x + c, x + a + c))
      const y0 = Math.max(0, Math.min(y, y + b, y + d, y + b + d))
      const x1 = Math.min(viewport.width, Math.max(x, x + a, x + c, x + a + c))
      const y1 = Math.min(viewport.height, Math.max(y, y + b, y + d, y + b + d))
      // A thin illustration can be long. Ignore fragments only when small on both axes.
      if (x1 > x0 && y1 > y0 && Math.max(x1 - x0, y1 - y0) >= 8) {
        if (regions.length === 16) {
          return null
        }
        regions.push([x0, y0, x1 - x0, y1 - y0])
      }
    }
  }
  return regions
}
