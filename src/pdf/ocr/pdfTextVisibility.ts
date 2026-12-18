import type { TextContent } from 'pdfjs-dist/types/src/display/api'

export type PdfTextVisibility = 'none' | 'visible' | 'hidden' | 'mixed'

// PDF.js flattening preserves these painting and graphics-state operators.
type TextOperators = Record<
  'save' | 'restore' | 'paintFormXObjectBegin' | 'paintFormXObjectEnd' |
  'setTextRenderingMode' | 'setGState' |
  'showText' | 'showSpacedText' | 'nextLineShowText' | 'nextLineSetSpacingShowText',
  number
>

interface PaintOperations {
  fnArray: number[]
  argsArray: unknown[]
}

export function pdfTextVisibility(list: PaintOperations, ops: TextOperators): PdfTextVisibility {
  let paints = false
  let suppressed = false
  visitTextPaint(list, ops, (visible) => {
    paints ||= visible
    suppressed ||= !visible
  })
  return suppressed ? (paints ? 'mixed' : 'hidden') : (paints ? 'visible' : 'none')
}

/** Match PDF.js extraction to the original painting order. When normalization,
 * font mappings or reordered runs prevent an exact match, preserve the existing layer. */
export function visiblePdfTextContent(list: PaintOperations, ops: TextOperators, content: TextContent): TextContent | null {
  const glyphs: Array<{ char: string;
    visible: boolean }> = []
  visitTextPaint(list, ops, (visible, args) => {
    for (const value of args.flat(Infinity)) {
      if (value && typeof value === 'object' && 'unicode' in value && typeof value.unicode === 'string') {
        for (const char of units(value.unicode)) {
          glyphs.push({
            char,
            visible,
          })
        }
      }
    }
  })
  let offset = 0
  const items: TextContent['items'] = []
  let pendingSpace = false
  for (const item of content.items) {
    if (!('str' in item)) {
      continue
    }
    const text = units(item.str)
    if (text.length === 0) {
      pendingSpace ||= Boolean(item.str)
      continue
    }
    const visible = glyphs[offset]?.visible
    if (text.some((char, index) => glyphs[offset + index]?.char !== char ||
        glyphs[offset + index]?.visible !== visible)) {
      return null
    }
    offset += text.length
    if (visible) {
      items.push(pendingSpace ? {
        ...item,
        str: ` ${item.str}`,
      } : item)
    } else if (item.hasEOL) {
      const previous = items.at(-1)
      if (previous && 'str' in previous) {
        items[items.length - 1] = {
          ...previous,
          hasEOL: true,
        }
      }
    }
    pendingSpace = false
  }
  return offset === glyphs.length && items.length ? {
    ...content,
    items,
  } : null
}

function units(value: string): string[] {
  return [...value.normalize('NFKC').replace(/\s/gu, '')]
}

function visitTextPaint(list: PaintOperations, ops: TextOperators,
  visit: (visible: boolean, args: unknown[]) => void): void {
  let state = {
    mode: 0,
    fill: 1,
    stroke: 1,
  }
  const stack: typeof state[] = []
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
      visit(fill || stroke, args)
    }
  }
}
