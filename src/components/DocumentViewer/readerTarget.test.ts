// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest'
import { readerSectionSelector, scrollToReaderElement } from './readerTarget'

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
