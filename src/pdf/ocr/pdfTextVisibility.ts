export type PdfTextVisibility = 'none' | 'visible' | 'hidden' | 'mixed'

// PDF.js flattening preserves these painting and graphics-state operators.
type TextOperators = Record<
  'save' | 'restore' | 'paintFormXObjectBegin' | 'paintFormXObjectEnd' |
  'setTextRenderingMode' | 'setGState' |
  'showText' | 'showSpacedText' | 'nextLineShowText' | 'nextLineSetSpacingShowText',
  number
>

export function pdfTextVisibility(
  list: {
    fnArray: number[]
    argsArray: unknown[]
  },
  ops: TextOperators,
): PdfTextVisibility {
  let state = {
    mode: 0,
    fill: 1,
    stroke: 1,
  }
  const stack: typeof state[] = []
  let paints = false
  let suppressed = false
  for (const [index, operation] of list.fnArray.entries()) {
    if (operation === ops.save || operation === ops.paintFormXObjectBegin) {
      stack.push({ ...state })
    } else if (operation === ops.restore || operation === ops.paintFormXObjectEnd) {
      state = stack.pop() ?? state
    } else if (operation === ops.setTextRenderingMode) {
      const args = list.argsArray[index]
      if (Array.isArray(args) && Number.isInteger(args[0])) {
        state.mode = args[0]
      }
    } else if (operation === ops.setGState) {
      const args = list.argsArray[index]
      if (Array.isArray(args) && Array.isArray(args[0])) {
        for (const entry of args[0]) {
          if (!Array.isArray(entry) || typeof entry[1] !== 'number' || !Number.isFinite(entry[1])) {
            continue
          }
          if (entry[0] === 'ca') {
            state.fill = entry[1]
          } else if (entry[0] === 'CA') {
            state.stroke = entry[1]
          }
        }
      }
    } else if (operation === ops.showText || operation === ops.showSpacedText ||
        operation === ops.nextLineShowText || operation === ops.nextLineSetSpacingShowText) {
      const args = list.argsArray[index]
      if (!Array.isArray(args) || args.length === 0) {
        continue
      }
      const style = state.mode & 3
      const fill = (style === 0 || style === 2) && state.fill > 0
      const stroke = (style === 1 || style === 2) && state.stroke > 0
      if (!fill && !stroke) {
        suppressed = true
      } else {
        paints = true
      }
    }
  }
  return suppressed ? (paints ? 'mixed' : 'hidden') : (paints ? 'visible' : 'none')
}
