import type { OutlineEntry } from '../../viewers/types'

/** EPUB type is a literal colon-named attribute on the sanitized HTML surface. */
function inNavigation(heading: HTMLElement, article: HTMLElement): boolean {
  for (let node: HTMLElement | null = heading; node && node !== article; node = node.parentElement) {
    if (node.matches('nav, [role~="navigation"], [role~="doc-toc"]') || node.getAttribute('epub:type')?.split(/\s+/).includes('toc')) {
      return true
    }
  }
  return false
}

/** A line break contributes a space even in collapsed content, where rendered text
 * is unavailable. Inline formatting can split a word across several text nodes. */
function headingLabel(heading: HTMLElement): string {
  let text = heading.textContent
  if (heading.childElementCount && heading.querySelector('br')) {
    text = ''
    const walker = heading.ownerDocument.createTreeWalker(heading, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (node.nodeName === 'BR') {
        text += ' '
      } else if (node.nodeType === Node.TEXT_NODE) {
        text += node.nodeValue
      }
    }
  }
  return text.replace(/\s+/g, ' ').trim()
}

/** Imported audiobooks may have missing or duplicate section markers. Keep their
 * destinations in the mounted reader, leaving the narration source untouched. */
export function buildHtmlOutline(article: HTMLElement, destinations?: HTMLElement[]): OutlineEntry[] {
  const roots: OutlineEntry[] = []
  const parents: {
    rank: number
    entry: OutlineEntry
  }[] = []
  let count = 0
  for (const heading of article.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6')) {
    const target = destinations ? String(destinations.length) : heading.dataset.papercutSection
    const ordinal = Number(target)
    if (target !== String(ordinal) || !Number.isSafeInteger(ordinal) || ordinal < 0 || inNavigation(heading, article)) {
      continue
    }
    const label = headingLabel(heading)
    if (!label) {
      continue
    }
    destinations?.push(heading)
    const rank = Number(heading.tagName.slice(1))
    while (parents.length && parents[parents.length - 1].rank >= rank) {
      parents.pop()
    }
    const entry: OutlineEntry = {
      label,
      target,
      children: [],
    }
    const siblings = parents.at(-1)?.entry.children ?? roots
    siblings.push(entry)
    parents.push({
      rank,
      entry,
    })
    count++
  }
  return count >= 2 ? roots : []
}
