// @vitest-environment jsdom
import {
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import {
  readerPassagePath,
  readerSectionSelector,
  scrollToReaderElement,
  scrollToReaderRange,
} from './readerTarget'

describe('reader search-result section targets', () => {
  it('maps persisted section ordinals to generated reader markers', () => {
    expect(readerSectionSelector(12)).toBe('[data-papercut-section="12"]')
  })

  it('rejects values that cannot be persisted section ordinals', () => {
    expect(readerSectionSelector(-1)).toBeNull()
    expect(readerSectionSelector(1.5)).toBeNull()
    expect(readerSectionSelector(undefined)).toBeNull()
  })
})

it('matches older saved passages past a retained block without using the renumbered draft index', () => {
  const reader = document.createElement('article')
  reader.innerHTML = '<div class="document-html-content"><section><p data-papercut-translation-review="original">Uno</p><p data-papercut-section="0"><b>Two</b></p></section></div>'
  const original = document.createElement('div')
  original.innerHTML = '<section><p data-papercut-section="0">Uno</p><p data-papercut-section="1"><b>Dos</b></p></section>'
  const [first, second] = reader.querySelectorAll('p')
  const visible = new DOMRect(0, 20, 400, 50)
  vi.spyOn(first, 'getBoundingClientRect').mockReturnValue(visible)
  vi.spyOn(second, 'getBoundingClientRect').mockReturnValue(visible)
  const path = readerPassagePath(reader, second.querySelector('b')!.firstChild, first)
  expect(original.querySelector(path!)?.innerHTML).toBe('<b>Dos</b>')
  expect(original.querySelector(readerPassagePath(reader, null, second)!)?.textContent).toBe('Dos')
  vi.spyOn(second, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, -100, 400, 20))
  const retainedPath = readerPassagePath(reader, null, second)!
  expect(original.querySelector(retainedPath)?.textContent).toBe('Uno')
  expect(reader.querySelector('.document-html-content')?.querySelector(retainedPath)).toBe(first)
  original.querySelectorAll('p')[1].remove()
  expect(original.querySelector(path!)).toBeNull()
})

it('jumps directly to distant endnotes in illustrated books', () => {
  const target = document.createElement('a')
  const offset = window.innerHeight * 5
  vi.spyOn(target, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, offset, 10, 10))
  const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  try {
    scrollToReaderElement(target)
    expect(scroll).toHaveBeenCalledWith({ top: window.scrollY + offset - 120, behavior: 'instant' })
  } finally {
    scroll.mockRestore()
  }
})

it('reveals an enclosing disclosure without expanding the summary destination or its sibling', () => {
  const article = document.createElement('article')
  article.innerHTML = `<details><summary>Outer</summary><details><summary><h2>Inner</h2></summary>
    <p>Inside</p></details></details><details><summary>Other</summary></details>`
  const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  try {
    scrollToReaderElement(article.querySelector('h2')!)
    expect(Array.from(article.querySelectorAll('details'), details => details.open)).toEqual([true, false, false])
  } finally {
    scroll.mockRestore()
  }
})

it('keeps an opening search hit and both toolbar rows clear of the status bar', () => {
  const header = document.createElement('header')
  header.style.scrollMarginTop = '62px'
  header.getBoundingClientRect = () => new DOMRect(0, 82, 390, 106)
  const range = document.createRange()
  const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  try {
    range.getBoundingClientRect = () => new DOMRect(10, window.innerHeight / 2 + 42, 200, 24)
    scrollToReaderRange(range, header)
    expect(scroll).toHaveBeenLastCalledWith(expect.objectContaining({ top: 0 }))

    range.getBoundingClientRect = () => new DOMRect(10, window.innerHeight / 2 + 300, 200, 24)
    scrollToReaderRange(range, header)
    expect(scroll).toHaveBeenLastCalledWith(expect.objectContaining({ top: 300 }))
  } finally {
    scroll.mockRestore()
  }
})

it('preserves both toolbar rows for an opening section or hash and jumps normally to a later section', () => {
  const shell = document.createElement('div')
  shell.className = 'app-reader'
  shell.innerHTML = '<header class="doc-header" style="scroll-margin-top:62px"></header><section id="chapter"></section>'
  const section = shell.querySelector('section')!
  shell.querySelector('header')!.getBoundingClientRect = () => new DOMRect(0, 82, 390, 106)
  const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  try {
    section.getBoundingClientRect = () => new DOMRect(0, 224, 390, 2000)
    scrollToReaderElement(section)
    expect(scroll).toHaveBeenLastCalledWith(expect.objectContaining({ top: 0 }))
    section.getBoundingClientRect = () => new DOMRect(0, 1224, 390, 2000)
    scrollToReaderElement(section)
    expect(scroll).toHaveBeenLastCalledWith(expect.objectContaining({ top: 1104 }))
  } finally {
    scroll.mockRestore()
  }
})

it('returns to the same unindexed table cell in either reader', () => {
  const makeReader = (cell: string) => {
    const reader = document.createElement('article')
    reader.innerHTML = `<div class="document-html-content"><p data-papercut-section="0">Intro</p><table><tbody><tr><th>Term</th><td>1</td><td><em>${cell}</em></td></tr></tbody></table><p data-papercut-section="1">End</p></div>`
    for (const el of reader.querySelectorAll('p, td, th')) {
      vi.spyOn(el, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 20, 400, 50))
    }
    return reader
  }
  const original = makeReader('Une petite carte')
  const draft = makeReader('A small map')
  for (const [from, to] of [[draft, original], [original, draft]]) {
    const target = to.querySelector('.document-html-content')!
    const word = from.querySelector('td em')!
    const path = readerPassagePath(from, word.firstChild, null)!
    expect(target.querySelector(path)).toBe(to.querySelector('td em')!.parentElement)
    expect(target.querySelector(readerPassagePath(from, null, from.querySelector('th'))!)).toBe(to.querySelector('th'))
    expect(target.querySelector(readerSectionSelector(1)!)?.textContent).toBe('End')
  }
})
