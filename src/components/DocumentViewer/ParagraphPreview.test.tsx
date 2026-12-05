// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import '../../i18n'
import { DocumentViewer } from './DocumentViewer'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('../../viewers/PdfViewer', () => ({ PdfViewer: () => null }))

let root: Root
let host: HTMLDivElement
const content = '<html lang="es"><body><p>Hola.</p><section lang="fr-CA"><p data-papercut-section="7">Un  <em>beau</em> matin.</p></section></body></html>'
const button = (name: string) => Array.from(document.querySelectorAll('button')).find(el => (el.getAttribute('aria-label') ?? el.textContent) === name)
async function click(name: string) {
  const target = button(name)
  expect(target, name).toBeDefined()
  await act(async () => target!.click())
}
async function render(url = '/uploads/abcd.html', format = 'epub', html = content, sourceFormattingUncertain = false) {
  await act(async () => root.render(<DocumentViewer content={html} url={url} format={format} sourceFormattingUncertain={sourceFormattingUncertain} onClose={() => {}} />))
}
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('CSS', {})
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  invoke.mockReset().mockImplementation(async command => command === 'paragraph_translation_preview_enabled')
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('reader paragraph preview', () => {
  it('sends only the selected paragraph on request and renders semantic text on both sides', async () => {
    await render()
    const range = document.createRange()
    range.selectNodeContents(host.querySelector('article em')!)
    window.getSelection()!.addRange(range)
    await click('Preview Paragraph')
    const dialog = document.querySelector('[role="dialog"]')!
    expect(dialog.textContent).toContain('Un beau matin.')
    expect(dialog.querySelector('select')?.value).toBe('fr')
    expect(invoke).toHaveBeenCalledTimes(1)
    invoke.mockResolvedValueOnce({
      source: [{ text: 'Un beau matin.', bold: false, italic: true }],
      translation: [{ text: 'A <fine> morning.', bold: true, italic: false }],
      formattingPreserved: true,
    })
    await click('Generate English Draft')
    expect(invoke).toHaveBeenLastCalledWith('preview_translation_paragraph', {
      documentUrl: '/uploads/abcd.html', sectionOrdinal: 7, paragraphText: 'Un beau matin.', sourceLanguage: 'fr',
    })
    expect(dialog.querySelector('[lang=fr] em')?.textContent).toBe('Un beau matin.')
    expect(dialog.querySelector('[lang=en] strong')?.textContent).toBe('A <fine> morning.')
    expect(dialog.querySelector('fine')).toBeNull()
    await click('Close')
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(host.querySelector('article em')?.textContent).toBe('beau')
  })

  it('keeps a translated link together across emphasis runs and uses reader confirmation', async () => {
    await render('/uploads/abcd.html', 'html', '<html lang="es"><p>El pan.</p></html>')
    await click('Preview Paragraph')
    const link = {id: 0, href: 'https://example.org/pan'}
    invoke.mockResolvedValueOnce({
      source: [{text: 'El pan.', bold: false, italic: false}],
      translation: [
        {text: 'The ', bold: false, italic: false, link},
        {text: 'bread', bold: false, italic: true, link},
      ],
      formattingPreserved: true,
    })
    await click('Generate English Draft')
    const anchors = document.querySelectorAll<HTMLAnchorElement>('[lang=en] a')
    expect(anchors).toHaveLength(1)
    expect(anchors[0].textContent).toBe('The bread')
    expect(anchors[0].querySelector('em')?.textContent).toBe('bread')
    await act(async () => { anchors[0].click(); await new Promise(requestAnimationFrame) })
    expect(document.querySelector('.paragraph-preview-dialog')).toBeNull()
    expect(document.querySelector('[role=dialog] code')?.textContent).toBe(link.href)
  })

  it('confirms external links and follows footnotes inside a saved English reader', async () => {
    const href = 'https://example.org/report?lang=fr#intro'
    await render('/uploads/abcd.html', 'html', `<html lang="en"><body><p>Read the <a href="${href}">report</a><a href="#note">[1]</a>.</p><details><summary>Notes</summary><p id="note">Source.</p></details></body></html>`)
    const links = host.querySelectorAll<HTMLAnchorElement>('article a')
    await act(async () => links[0].click())
    expect(document.querySelector('[role=dialog] code')?.textContent).toBe(href)
    await click('Cancel')
    const scroll = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
    await act(async () => links[1].click())
    expect(host.querySelector('article details')?.hasAttribute('open')).toBe(true)
    expect(scroll).toHaveBeenCalled()
    expect(document.querySelector('[role=dialog]')).toBeNull()
  })

  it('shows import uncertainty beside the source before asking the model for a draft', async () => {
    await render('/uploads/abcd.html', 'epub', content, true)
    await click('Preview Paragraph')
    expect(document.querySelector('.paragraph-preview-columns section')?.textContent)
      .toContain('Source formatting may be incomplete')
    await click('Close')
    await render()
    await click('Preview Paragraph')
    expect(document.querySelector('[role=dialog]')?.textContent)
      .not.toContain('Source formatting may be incomplete')
  })

  it('keeps the original visible on rejection and announces plain-text fallback', async () => {
    await render('/uploads/abcd.html', 'html')
    await click('Preview Paragraph')
    invoke.mockRejectedValueOnce({code: 'preview-rejected', message: 'Paragraph contains a protected link.'})
    await click('Generate English Draft')
    const dialog = document.querySelector('[role="dialog"]')!
    expect(dialog.querySelector('[role=alert]')?.textContent).toContain('protected link')
    expect(dialog.querySelector('[lang=es]')?.textContent).toBe('Hola.')
    invoke.mockResolvedValueOnce({
      source: [{ text: 'Hola.', bold: false, italic: false }],
      translation: [{ text: 'Hello.', bold: false, italic: false }],
      formattingPreserved: false,
    })
    await click('Generate English Draft')
    expect(dialog.textContent).toContain('Hello.')
    expect(dialog.querySelector('[role=status]')?.textContent).toContain('plain text')
  })

  it('discards a late result when changing paragraphs or opening another document', async () => {
    await render()
    await click('Preview Paragraph')
    let resolve!: (result: unknown) => void
    const pending = () => new Promise(done => { resolve = done })
    invoke.mockImplementationOnce(pending)
    await click('Generate English Draft')
    await click('Next Paragraph')
    const result = {source: [], translation: [{ text: 'Old result', bold: false, italic: false }], formattingPreserved: true}
    await act(async () => resolve(result))
    expect(document.querySelector('[role=dialog]')?.textContent).toContain('Un beau matin.')
    expect(document.body.textContent).not.toContain('Old result')
    invoke.mockImplementationOnce(pending)
    await click('Generate English Draft')
    await render('/uploads/aeee.html')
    await act(async () => resolve(result))
    expect(document.querySelector('[role=dialog]')).toBeNull()
    expect(document.body.textContent).not.toContain('Old result')
  })

  it('retains source links and inherited bold and inline italics before and after rejection', async () => {
    await render('/uploads/abcd.html', 'html', '<html lang="fr"><body><strong><p>Un <a href="#note"><i>lien</i></a>.</p></strong></body></html>')
    await click('Preview Paragraph')
    const source = document.querySelector('[role=dialog] [lang=fr]')!
    expect(source.querySelector('strong em')?.textContent).toBe('lien')
    expect(source.querySelector('a')?.getAttribute('href')).toBe('#note')
    invoke.mockRejectedValueOnce('Protected paragraph.')
    await click('Generate English Draft')
    expect(source.textContent).toBe('Un lien.')
    expect(source.querySelector('strong em')?.textContent).toBe('lien')
  })

  it('explains an empty document without offering generation', async () => {
    await render('/uploads/abcd.html', 'html', '<h1>Title only</h1>')
    await click('Preview Paragraph')
    expect(document.querySelector('[role=dialog]')?.textContent).toContain('no paragraphs')
    expect(button('Generate English Draft')).toBeUndefined()
  })

  it('restores the reading position and focus on Escape, including while a draft is pending', async () => {
    const scroll = vi.spyOn(window, 'scrollY', 'get').mockReturnValue(470)
    const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
    await render()
    await click('Preview Paragraph')
    invoke.mockImplementationOnce(() => new Promise(() => {}))
    await click('Generate English Draft')
    scroll.mockReturnValue(510)
    await act(async () => { document.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})) })
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(scrollTo).toHaveBeenCalledWith({left: 0, top: 470, behavior: 'instant'})
    expect(document.activeElement).toBe(button('Preview Paragraph'))
    expect(document.documentElement.style.overflow).toBe('')
  })

  it('does not probe for a model or show a preview on mobile', async () => {
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Android')
    await render()
    expect(invoke).not.toHaveBeenCalled()
    expect(button('Preview Paragraph')).toBeUndefined()
  })

  it('requires a desktop opt-in and an uploaded reading document', async () => {
    await render('/documents/sample.html', 'html')
    expect(invoke).not.toHaveBeenCalled()
    expect(button('Preview Paragraph')).toBeUndefined()
    invoke.mockResolvedValueOnce(false)
    await render()
    expect(invoke).toHaveBeenCalledWith('paragraph_translation_preview_enabled', undefined)
    expect(button('Preview Paragraph')).toBeUndefined()
  })
})
