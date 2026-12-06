import { Fragment, useEffect, useMemo, useRef, useState, type RefObject } from 'react'
import { getExternalLinkUrl, getInternalDocumentHash } from './linkUtils'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../AppDialog/AppDialog'
import {
  paragraphPreviewEnabled,
  previewTranslationParagraph,
  type ParagraphPreviewResult,
  type ParagraphPreviewRun,
} from '../../translation/api/nativeTranslation'
import { formatLanguageLabel } from '../../translation/utils/presentation'

type SourceLanguage = 'es' | 'fr'
interface Props {
  documentUrl: string
  onFollowLink: (href: string) => void
  sourceFormattingUncertain?: boolean
  readerRef: RefObject<HTMLElement | null>
}

function paragraphOf(node: Node | null) {
  return (node instanceof Element ? node : node?.parentElement)?.closest('p') ?? null
}

// Stop language inheritance at the reader so the app's UI locale cannot select a source language.
function paragraphLanguage(paragraph: HTMLElement | undefined, reader: HTMLElement) {
  const declared = paragraph?.closest<HTMLElement>('[lang]')
  const language = declared && reader.contains(declared) ? declared.lang.toLowerCase().split('-')[0] : ''
  return language === 'es' || language === 'fr' ? language : ''
}

// The source pane can show the reader’s links before a native draft is available.
function localSourceRuns(paragraph: HTMLElement | undefined): ParagraphPreviewRun[] {
  const runs: ParagraphPreviewRun[] = []
  if (!paragraph) return runs
  const anchors = Array.from(paragraph.querySelectorAll('a[href]'))
  const walker = paragraph.ownerDocument.createTreeWalker(paragraph, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      if (node instanceof Element) {
        if (node.matches('script, style, svg, [hidden], [aria-hidden="true"]')) return NodeFilter.FILTER_REJECT
        if (node.localName !== 'br') return NodeFilter.FILTER_SKIP
      }
      return NodeFilter.FILTER_ACCEPT
    },
  })
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement
    const previous = runs.at(-1)
    let text = node instanceof Element ? ' ' : (node.textContent ?? '').replace(/\s+/gu, ' ')
    if (!previous || previous.text.endsWith(' ')) text = text.trimStart()
    if (!text) continue
    const bold = Boolean(parent?.closest('strong,b'))
    const italic = Boolean(parent?.closest('em,i'))
    const strikethrough = Boolean(parent?.closest('s'))
    const underline = Boolean(parent?.closest('u'))
    const small = Boolean(parent?.closest('small'))
    const superscript = Boolean(parent?.closest('sup'))
    const a = parent?.closest<HTMLAnchorElement>('a[href]')
    const href = a?.getAttribute('href')
    const link = a && href ? { id: anchors.indexOf(a), href } : undefined
    if (previous && previous.bold === bold && previous.italic === italic && previous.small === small &&
        previous.strikethrough === strikethrough && previous.underline === underline &&
        previous.superscript === superscript && previous.link?.id === link?.id) previous.text += text
    else runs.push({ text, bold, italic, superscript, strikethrough, underline, small, link })
  }
  const last = runs.at(-1)
  if (last) last.text = last.text.trimEnd()
  return runs
}

// One source anchor can span several emphasis runs. Its ID keeps adjacent links to the same URL distinct.
function Runs({ runs, onFollow }: { runs: ParagraphPreviewRun[]; onFollow: (href: string) => void }) {
  const pieces = []
  for (let i = 0; i < runs.length;) {
    const start = i
    const link = runs[i].link
    const content = []
    do {
      const run = runs[i++]
      let text = <Fragment>{run.text}</Fragment>
      if (run.italic) text = <em>{text}</em>
      if (run.bold) text = <strong>{text}</strong>
      if (run.strikethrough) text = <s>{text}</s>
      if (run.underline) text = <u>{text}</u>
      if (run.small) text = <small>{text}</small>
      if (run.superscript) text = <sup>{text}</sup>
      content.push(<Fragment key={i}>{text}</Fragment>)
    } while (link && i < runs.length && runs[i].link?.id === link.id)
    if (link && (getInternalDocumentHash(link.href) || getExternalLinkUrl(link.href))) {
      pieces.push(<a key={start} href={link.href} onAuxClick={event => event.preventDefault()}
        onClick={event => { event.preventDefault(); onFollow(link.href) }}>{content}</a>)
    } else pieces.push(<Fragment key={start}>{content}</Fragment>)
  }
  return pieces
}

export function ParagraphPreview({ documentUrl, readerRef, sourceFormattingUncertain, onFollowLink }: Props) {
  const { t, i18n } = useTranslation()
  const [enabled, setEnabled] = useState(false)
  const [paragraphs, setParagraphs] = useState<HTMLParagraphElement[] | null>(null)
  const [index, setIndex] = useState(0)
  const [language, setLanguage] = useState<SourceLanguage | ''>('')
  const [result, setResult] = useState<ParagraphPreviewResult | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const request = useRef(0)
  const lastClicked = useRef<HTMLParagraphElement | null>(null)
  const position = useRef({ left: 0, top: 0 })
  const buttonRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    let active = true
    void paragraphPreviewEnabled().then(value => { if (active) setEnabled(value) })
    return () => { active = false }
  }, [])

  useEffect(() => {
    const reader = readerRef.current
    if (!enabled || !reader) return
    const clicked = (event: MouseEvent) => {
      lastClicked.current = paragraphOf(event.target instanceof Node ? event.target : null)
    }
    reader.addEventListener('click', clicked)
    return () => reader.removeEventListener('click', clicked)
  }, [enabled, readerRef])

  const open = paragraphs !== null
  useEffect(() => {
    if (!open) return
    const style = document.documentElement.style
    const previous = style.overflow
    style.overflow = 'hidden'
    return () => { style.overflow = previous }
  }, [open])

  // Native work can finish after navigation or dismissal. Invalidate its result before resetting the UI.
  function clearDraft() {
    request.current++
    setBusy(false)
    setResult(null)
    setError('')
  }

  function select(rows: HTMLParagraphElement[], next: number) {
    clearDraft()
    setIndex(next)
    setLanguage(paragraphLanguage(rows[next], readerRef.current!))
  }

  function openPreview() {
    const reader = readerRef.current
    if (!reader) return
    const rows = Array.from(reader.querySelectorAll('p')).filter(p => p.textContent?.trim() && !p.closest('[hidden], [aria-hidden="true"]'))
    const selection = reader.ownerDocument.getSelection()
    const anchor = paragraphOf(selection?.anchorNode ?? null)
    const selected = anchor && anchor === paragraphOf(selection?.focusNode ?? null) ? anchor : lastClicked.current
    const selectedIndex = selected ? rows.indexOf(selected) : -1
    const next = selectedIndex >= 0 ? selectedIndex : Math.max(0, rows.findIndex(p => {
      const bounds = p.getBoundingClientRect()
      return bounds.bottom > 0 && bounds.top < window.innerHeight
    }))
    position.current = { left: window.scrollX, top: window.scrollY }
    buttonRef.current?.focus({ preventScroll: true })
    select(rows, next)
    setParagraphs(rows)
  }

  function closePreview() {
    clearDraft()
    setParagraphs(null)
    if (window.scrollX !== position.current.left || window.scrollY !== position.current.top) {
      window.scrollTo({ ...position.current, behavior: 'instant' })
    }
  }

  function followLink(href: string) {
    closePreview()
    requestAnimationFrame(() => onFollowLink(href))
  }

  const paragraph = paragraphs?.[index]
  const localSource = useMemo(() => localSourceRuns(paragraph), [paragraph])
  const paragraphText = (paragraph?.innerText ?? paragraph?.textContent ?? '').replace(/\s+/gu, ' ').trim()

  // Native preview matches visible text against the saved HTML. A section ordinal disambiguates repeated prose.
  async function generate() {
    if (!paragraph || !paragraphText || !language || busy) return
    const token = ++request.current
    setBusy(true)
    setError('')
    setResult(null)
    const ordinal = paragraph.dataset.papercutSection
    const sectionOrdinal = ordinal && /^(0|[1-9]\d*)$/.test(ordinal) ? Number(ordinal) : undefined
    try {
      const draft = await previewTranslationParagraph({
        documentUrl, paragraphText, sourceLanguage: language,
        ...(Number.isSafeInteger(sectionOrdinal) ? { sectionOrdinal } : {}),
      })
      if (request.current === token) setResult(draft)
    } catch (reason) {
      if (request.current === token) setError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      if (request.current === token) setBusy(false)
    }
  }

  if (!enabled) return null
  return <>
    <button type="button" ref={buttonRef} className="find-btn paragraph-preview-open" aria-haspopup="dialog"
      onMouseDown={event => event.preventDefault()} onClick={openPreview}>
      {t('translation.paragraphPreview.open')}
    </button>
    {paragraphs && createPortal(
      <AppDialog title={t('translation.paragraphPreview.title')} onCancel={closePreview} showCloseButton
        className="paragraph-preview-dialog" fallbackFocusRef={buttonRef}
        actions={paragraph && <button type="button" className="app-dialog-submit" disabled={!language || busy}
          onClick={() => void generate()}>{t('translation.paragraphPreview.generate')}</button>}>
        {paragraph ? <>
          <div className="paragraph-preview-controls">
            <button type="button" className="app-dialog-cancel" disabled={index === 0} onClick={() => select(paragraphs, index - 1)}>
              {t('translation.paragraphPreview.previous')}
            </button>
            <span>{t('translation.paragraphPreview.paragraph', { index: index + 1, total: paragraphs.length })}</span>
            <button type="button" className="app-dialog-cancel" disabled={index === paragraphs.length - 1} onClick={() => select(paragraphs, index + 1)}>
              {t('translation.paragraphPreview.next')}
            </button>
          </div>
          <label className="paragraph-preview-language">{t('translation.workbench.source')}
            <select value={language} onChange={event => {
              clearDraft()
              setLanguage(event.target.value as SourceLanguage | '')
            }}>
              <option value="">{t('translation.paragraphPreview.chooseLanguage')}</option>
              {(['es', 'fr'] as const).map(code => <option key={code} value={code}>{formatLanguageLabel(code, i18n.language, t)}</option>)}
            </select>
          </label>
          <div className="paragraph-preview-columns">
            <section><h3>{t('translation.workbench.source')}</h3>
              <p lang={language || undefined} dir="auto"><Runs onFollow={followLink} runs={result?.source ?? localSource} /></p>
              {sourceFormattingUncertain && <p>{t('library.status.sourceFormattingWarnings')}</p>}
            </section>
            <section><h3>{t('translation.paragraphPreview.draft')}</h3>
              {result && <p lang="en" dir="ltr"><Runs onFollow={followLink} runs={result.translation} /></p>}
            </section>
          </div>
          <div role="status">{busy ? t('translation.workbench.translating')
            : result ? t(result.formattingPreserved ? 'translation.paragraphPreview.ready' : 'translation.paragraphPreview.plain') : ''}
            {result && !result.formattingPreserved && result.source.some(run => run.link) &&
              <> {t('translation.paragraphPreview.link')}</>}
          </div>
          {error && <p role="alert" className="app-dialog-error">{error}</p>}
        </> : <p>{t('translation.paragraphPreview.empty')}</p>}
      </AppDialog>, document.body)}
  </>
}
