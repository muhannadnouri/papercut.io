import { isIOSWebKit } from '../../utils/platform'
import {
  findReaderTextMatches,
  type ReaderTextMatch,
} from './readerTextRanges'

const SEARCH_TARGET_HIGHLIGHT_NAME = 'search-target'

export function decodeReaderHash(value: string): string {
  try {
    return decodeURIComponent(value)
  } catch {
    return value
  }
}

export function readerSectionSelector(sectionIndex: number | undefined): string | null {
  return Number.isSafeInteger(sectionIndex) && sectionIndex !== undefined && sectionIndex >= 0
    ? `[data-papercut-section="${sectionIndex}"]`
    : null
}

const draftBlocks = 'td, th, [data-papercut-section], [data-papercut-translation-review="original"]:not(span)'

/** Retained blocks are left out of the draft search index. Translation keeps block containers
 * in place, so a body-relative path can also locate passages in older saved drafts. */
export function readerPassagePath(reader: HTMLElement, selected: Node | null, clicked: Element | null): string | undefined {
  const body = reader.querySelector('.document-html-content')
  if (!body) return
  const visible = (node: Element) => {
    const rect = node.getBoundingClientRect()
    return rect.height > 0 && rect.bottom > 0 && rect.top < window.innerHeight
  }
  const selectedElement = selected instanceof Element ? selected : selected?.parentElement
  const explicit = [selectedElement, clicked].map(node => node?.closest(draftBlocks))
    .find(node => node && body.contains(node) && visible(node))
  const block = explicit ?? Array.from(body.querySelectorAll(draftBlocks)).find(visible)
  return block ? readerBlockPath(body, block) : undefined
}

export function readerBlockPath(body: Element, block: Element): string | undefined {
  if (!body.contains(block)) return
  const parts: string[] = []
  for (let el: Element | null = block; el && el !== body; el = el.parentElement) {
    if (!/^[a-z][a-z0-9-]*$/.test(el.localName)) return
    let position = 1
    for (let prev = el.previousElementSibling; prev; prev = prev.previousElementSibling) {
      if (prev.localName === el.localName) position++
    }
    parts.unshift(el.localName + ':nth-of-type(' + position + ')')
  }
  return ':scope > ' + parts.join(' > ') + ':is(' + draftBlocks + ')'
}

export function clearSearchTargetHighlight(root: HTMLElement): void {
  const doc = root.ownerDocument
  clearSearchTargetRegistry(doc)
  root.querySelectorAll('mark[data-search-target]').forEach((mark) => {
    const parent = mark.parentNode
    if (!parent) {
      return
    }
    parent.replaceChild(doc.createTextNode(mark.textContent ?? ''), mark)
    parent.normalize()
  })
}

// Search-result jumps deliberately avoid rewriting large reader DOMs. The old
// <mark> insertion path could destabilize iOS/WebKit after deep EPUB jumps, so
// the normal path is now: find a live Range, register a named CSS Highlight,
// then scroll to the Range rect. The DOM fallback is only for non-iOS WebViews
// that do not expose CSS.highlights.
export function highlightFirstSearchTarget(root: HTMLElement, text: string): Range | null {
  return highlightSearchTarget(root, text, 0)
}

/** Highlight one occurrence without rebuilding or mutating the surrounding
 * reader DOM. OCR Find uses the occurrence index returned by its page counts. */
export function highlightSearchTarget(
  root: HTMLElement,
  text: string,
  occurrenceIndex: number,
  pdfWordWraps = false,
): Range | null {
  const match = findReaderTextMatches(root, text, occurrenceIndex + 1, pdfWordWraps)[occurrenceIndex]
  if (!match) {
    return null
  }
  const { range } = match
  if (setSearchTargetRegistryHighlight(root.ownerDocument, range)) {
    return range
  }

  if (!isIOSWebKit()) {
    const mark = markSearchTargetMatch(match)
    return mark ? rangeForElement(mark) : range
  }

  return range
}

// Own one CSS Highlight registry entry. Do not clear the whole registry here:
// audiobook playback owns "tts-current", and Find may own its own marks/ranges.
function setSearchTargetRegistryHighlight(doc: Document, range: Range): boolean {
  const view = doc.defaultView
  const registry = view?.CSS?.highlights
  if (!view || !registry) {
    return false
  }

  const highlight = new view.Highlight(range)
  registry.set(SEARCH_TARGET_HIGHLIGHT_NAME, highlight)
  return true
}

function clearSearchTargetRegistry(doc: Document): void {
  const registry = doc.defaultView?.CSS?.highlights
  if (!registry) {
    return
  }
  registry.get(SEARCH_TARGET_HIGHLIGHT_NAME)?.clear()
  registry.delete(SEARCH_TARGET_HIGHLIGHT_NAME)
}

// Older non-iOS WebViews keep the existing DOM fallback. Each Text node is
// wrapped independently so inline formatting remains intact across the match.
function markSearchTargetMatch(match: ReaderTextMatch): HTMLElement | null {
  let firstMark: HTMLElement | null = null
  for (const part of match.parts) {
    const parent = part.node.parentNode
    if (!parent) {
      continue
    }
    const doc = part.node.ownerDocument
    const text = part.node.data
    const mark = doc.createElement('mark')
    mark.dataset.searchTarget = 'true'
    mark.textContent = text.slice(part.startOffset, part.endOffset)

    const fragment = doc.createDocumentFragment()
    if (part.startOffset > 0) {
      fragment.appendChild(doc.createTextNode(text.slice(0, part.startOffset)))
    }
    fragment.appendChild(mark)
    if (part.endOffset < text.length) {
      fragment.appendChild(doc.createTextNode(text.slice(part.endOffset)))
    }
    parent.replaceChild(fragment, part.node)
    firstMark ??= mark
  }
  return firstMark
}

function rangeForElement(element: Element): Range {
  const range = element.ownerDocument.createRange()
  range.selectNodeContents(element)
  return range
}

export function scrollToReaderRange(range: Range, header: HTMLElement | null): void {
  scrollToReaderTarget(range.getBoundingClientRect(), window.innerHeight / 2, header)
}

function scrollToReaderTarget(rect: DOMRect, offset: number, header: HTMLElement | null, targetBottom = rect.bottom): void {
  const scrollY = window.scrollY
  let top = Math.max(scrollY + rect.top - offset, 0)
  // Keep an opening match and the complete toolbar together when both fit.
  if (header && top > 0 && scrollY + targetBottom <= window.innerHeight) {
    const safeTop = parseFloat(getComputedStyle(header).scrollMarginTop)
    if (safeTop > 0 && top < scrollY + header.getBoundingClientRect().bottom - safeTop) {
      top = 0
    }
  }
  window.scrollTo({
    top,
    // Distant jumps through lazy images can shift while the scroll animates.
    behavior: Math.abs(top - scrollY) > window.innerHeight ? 'instant' : readerScrollBehavior(),
  })
}

export function scrollToReaderElement(element: Element): void {
  // Reveal the passage before measuring it. The first summary is already visible
  // when closed, so jumping into its label should preserve that disclosure's state.
  for (let details = element.parentElement?.closest('details'); details; details = details.parentElement?.closest('details')) {
    if (!details.open && !details.querySelector(':scope > summary')?.contains(element)) {
      details.open = true
    }
  }
  const rect = element.getBoundingClientRect()
  const header = element.closest('.app-reader')?.querySelector<HTMLElement>('.doc-header') ?? null
  // An element jump reveals its opening, even when a section spans several screens.
  scrollToReaderTarget(rect, 120, header, rect.top)
}

export function readerScrollBehavior(): ScrollBehavior {
  return isIOSWebKit() ? 'auto' : 'smooth'
}
