import {
  expect,
  it,
  vi,
} from 'vitest'

it('keeps adjacent sentence punctuation in WebViews without Intl.Segmenter', async () => {
  vi.stubGlobal('Intl', Object.create(Intl, { Segmenter: { value: undefined } }))
  try {
    const { adjacentSentence } = await import('./contextPreview')
    const text = 'هل تصلح هذه الجملة؟ هذه هي الجملة الأخيرة.'
    expect(adjacentSentence(text, 'html', false)).toBe('هل تصلح هذه الجملة؟')
    expect(adjacentSentence(text, 'html', true)).toBe('هذه هي الجملة الأخيرة.')
  } finally {
    vi.unstubAllGlobals()
  }
})
