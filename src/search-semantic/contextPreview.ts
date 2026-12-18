import { isPdfWordWrap } from '../pdf/pdfWordWrap'

const sentenceSegmenter = typeof Intl.Segmenter === 'function'
  ? new Intl.Segmenter(undefined, { granularity: 'sentence' })
  : undefined

function displayText(text: string, format: string): string {
  return format === 'pdf'
    ? text.replace(/\r\n?/g, '\n').split(/\n[\t ]*\n+/).map(paragraph =>
      paragraph.split('\n').reduce((joined, line) => {
        const next = line.replace(/[\t ]+/g, ' ').trim()
        if (!next) {
          return joined
        }
        if (isPdfWordWrap(joined, next)) {
          return joined.slice(0, -1) + next
        }
        return joined ? `${joined} ${next}` : next
      }, ''),
    ).join('\n\n').trim()
    : text.trim()
}

function shorten(text: string, fromEnd = false): string {
  const characters = [...text]
  if (characters.length <= 400) {
    return text
  }
  if (fromEnd) {
    const suffix = characters.slice(-400).join('')
    const boundary = suffix.search(/\s/u)
    return `…${(boundary >= 0 ? suffix.slice(boundary) : suffix).trimStart()}`
  }
  const prefix = characters.slice(0, 400).join('')
  const boundary = prefix.search(/\s+\S*$/u)
  return `${(boundary > 0 ? prefix.slice(0, boundary) : prefix).trimEnd()}…`
}

/** Display only: reader targets always retain the original source text and offsets. */
export function contextPreview(text: string, format: string): string {
  return shorten(displayText(text, format))
}

export function adjacentSentence(text: string, format: string, before: boolean): string {
  const display = displayText(text, format)
  if (sentenceSegmenter) {
    const sentences = Array.from(sentenceSegmenter.segment(display), part => part.segment.trim())
    return shorten((before ? sentences[sentences.length - 1] : sentences[0]) ?? display, before)
  }
  // Older WebViews can lack both Intl.Segmenter and regular expression lookbehind.
  const parts = display.split(/([.!?؟。！？]+)\s+/u)
  const sentence = before ? parts[parts.length - 1] : parts[0] + (parts[1] ?? '')
  return shorten(sentence, before)
}
