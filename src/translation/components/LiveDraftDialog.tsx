import {
  Fragment,
  memo,
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import type { SearchOpenTarget } from '../../types/search'
import {
  getLiveDraftPage,
  type LiveDraftBlock,
} from '../api/nativeTranslation'
import { formatLanguageLabel } from '../utils/presentation'

const pageSize = 32

interface Props {
  jobId: string
  total: number
  active: boolean
  activityLabel?: string
  documentTitle?: string
  onCancelTranslation: () => Promise<void>
  savedUrl?: string
  onOpenSaved: (url: string, target?: SearchOpenTarget) => void | Promise<void>
}

const passageTags = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6'] as const

const openingCharacters = 32
const trailingSteps = 32
const typingIntervalMs = 45
const graphemes = typeof Intl.Segmenter === 'function' ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : null

function readingAtEnd(body: HTMLElement | null) {
  return body && body.scrollHeight - body.scrollTop - body.clientHeight <= 4 &&
    window.getSelection()?.isCollapsed && !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
}

// Keep text in normal inline flow so English wraps left to right across lines.
// A shared cursor also keeps the timing continuous across emphasis boundaries.
// After the opening characters, reveal longer passages in groups to cap the
// wait and the number of animated spans, regardless of paragraph length.
function typedText(text: string, cursor: { characters: number; groupSize: number }): ReactNode {
  if (!graphemes || !text) return text
  const pieces: ReactNode[] = []
  let from = 0
  let step = -1
  function append(end: number) {
    pieces.push(<span key={from} className="translation-live-character"
      style={{ animationDelay: step * typingIntervalMs + 'ms' }}>{text.slice(from, end)}</span>)
    from = end
  }
  for (const { index } of graphemes.segment(text)) {
    const position = cursor.characters++
    const nextStep = position < openingCharacters ? position
      : openingCharacters + Math.floor((position - openingCharacters) / cursor.groupSize)
    if (nextStep !== step) {
      if (index > from) append(index)
      step = nextStep
    }
  }
  append(text.length)
  return pieces
}

const DraftPassage = memo(function DraftPassage({ block, reveal }: { block: LiveDraftBlock;
  reveal: boolean }) {
  const length = reveal ? block.runs.reduce((sum, run) => sum + run.text.length, 0) : 0
  const cursor = { characters: 0, groupSize: Math.max(1, Math.ceil((length - openingCharacters) / trailingSteps)) }
  const { t, i18n } = useTranslation()
  const Tag = passageTags[block.headingLevel ?? 0] ?? 'p'
  return <article data-reader-path={block.readerPassagePath}>
    {block.retained && <small className="translation-live-note">{t('translation.progress.retainedPassage', {
      language: formatLanguageLabel(block.language, i18n.resolvedLanguage ?? i18n.language, t),
    })} {block.retentionReason && t(`translation.progress.retentionReasons.${block.retentionReason}`)}</small>}
    {block.formattingReview && <small className="translation-live-note">{t('translation.documents.formattingNeedsReview')}</small>}
    <Tag lang={block.language} dir={block.language === 'en' ? 'ltr' : 'auto'}>{block.runs.map((run, index) => {
      let content = <Fragment>{reveal ? typedText(run.text, cursor) : run.text}</Fragment>
      if (run.code) {
        content = <code>{content}</code>
      }
      if (run.italic) {
        content = <em>{content}</em>
      }
      if (run.bold) {
        content = <strong>{content}</strong>
      }
      if (run.small) {
        content = <small>{content}</small>
      }
      if (run.superscript) {
        content = <sup>{content}</sup>
      }
      if (run.href) {
        content = <span className="translation-live-link" title={run.href}>{content}</span>
      }
      return <Fragment key={index}>{content}</Fragment>
    })}</Tag>
  </article>
})

/** Fetch complete passages in bounded ranges. Extend the reading pane at the
 * end without replacing the selected text or moving the scroll position. */
export function LiveDraftDialog({ jobId, total, active, activityLabel, documentTitle, savedUrl, onCancelTranslation, onOpenSaved }: Props) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const [closing, setClosing] = useState(false)
  const [capacity, setCapacity] = useState(pageSize)
  const [rows, setRows] = useState<(LiveDraftBlock & { reveal?: boolean })[]>([])
  const [openedAt, setOpenedAt] = useState(0)
  const observedTotal = useRef(total)
  const arrivalOffset = useRef<number | null>(null)
  const [failed, setFailed] = useState(false)
  const viewport = useRef<HTMLDivElement>(null)
  const scrollPosition = useRef(0)
  const handedOff = useRef(false)
  const end = Math.min(total, capacity)
  const next = rows.length
  const needsPage = next < end
  const limit = Math.min(pageSize, capacity - rows.length)

  useLayoutEffect(() => {
    if (open && viewport.current) {
      viewport.current.scrollTop = scrollPosition.current
    }
  }, [open])

  useLayoutEffect(() => {
    const previous = observedTotal.current
    observedTotal.current = total
    if (!open || closing || !active) {
      arrivalOffset.current = null
    } else if (previous !== total) {
      arrivalOffset.current = previous === next && readingAtEnd(viewport.current) ? previous : null
    }
  }, [total, next, open, closing, active])

  useEffect(() => {
    if (!active || !open || failed || !needsPage) {
      return
    }
    let current = true
    void getLiveDraftPage(jobId, next, limit).then(page => {
      if (!current) {
        return
      }
      if (!page.blocks.length) {
        setFailed(true)
      } else {
        const arrival = arrivalOffset.current === next && readingAtEnd(viewport.current)
        const reveal = arrival ? page.blocks.findIndex(block => !block.retained) : -1
        const appended = page.blocks.map((block, i) => i === reveal ? {
          ...block,
          reveal: true,
        } : block)
        setRows(previous => [...previous, ...appended])
      }
    }).catch(() => {
      if (current) {
        setFailed(true)
      }
    })
    return () => {
      current = false
    }
  }, [jobId, open, active, failed, next, needsPage, limit])

  useEffect(() => {
    const last = viewport.current?.lastElementChild
    if (!last || !open || next !== end || end >= total || typeof IntersectionObserver === 'undefined') {
      return
    }
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) {
        setCapacity(capacity + pageSize)
      }
    }, {
      root: viewport.current,
      rootMargin: '0px 0px 160px 0px',
    })
    observer.observe(last)
    return () => observer.disconnect()
  }, [open, next, end, total, capacity])

  useEffect(() => {
    if (!open || closing || !savedUrl || active || handedOff.current) {
      return
    }
    handedOff.current = true
    const body = viewport.current
    const rect = body?.getBoundingClientRect()
    const visible = (node: Element | null | undefined) => {
      if (!node || !body?.contains(node) || !rect) {
        return false
      }
      const row = node.getBoundingClientRect()
      return row.bottom > rect.top && row.top < rect.bottom
    }
    const selection = window.getSelection()
    const anchor = selection?.anchorNode
    const selected = !selection?.isCollapsed && (anchor instanceof Element ? anchor : anchor?.parentElement)?.closest('article')
    const current = selected && visible(selected) ? selected : body && Array.from(body.children).find(visible)
    const path = current?.getAttribute('data-reader-path') ?? rows[0]?.readerPassagePath
    void onOpenSaved(savedUrl, path ? { readerPassagePath: path } : undefined)
  }, [active, open, closing, savedUrl, rows, onOpenSaved])

  useEffect(() => {
    if (!closing) {
      return
    }
    const timer = window.setTimeout(() => {
      setOpen(false)
      setClosing(false)
    }, 150)
    return () => window.clearTimeout(timer)
  }, [closing])

  function dismiss() {
    scrollPosition.current = viewport.current?.scrollTop ?? 0
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) {
      setOpen(false)
    } else {
      setClosing(true)
    }
  }

  if (!active && !(open && savedUrl)) {
    return null
  }
  return <>
    <button type="button" className="translation-live-trigger" aria-haspopup="dialog"
      onClick={event => {
        event.currentTarget.focus()
        setOpenedAt(total)
        setOpen(true)
      }}>{t('translation.progress.liveDraft')}</button>
    {open && <AppDialog title={t('translation.progress.draftTitle')} description={documentTitle}
      className={'translation-live-dialog' + (closing ? ' translation-live-closing' : '')} showCloseButton onCancel={dismiss}
      actions={<button type="button" className="translation-cancel-btn" onClick={() => {
        void onCancelTranslation()
      }}>
        {t('translation.progress.cancelTranslation')}
      </button>}>
      {active && activityLabel && <small className="translation-live-activity" role="status">
        <span className="spinner" aria-hidden="true" />{activityLabel}
      </small>}
      {failed && <div className="translation-live-controls" role="status">
        {t('translation.progress.draftLoadFailed')}
        <button type="button" onClick={() => setFailed(false)}>{t('common.retry')}</button>
      </div>}
      {!total && <small>{t('translation.progress.awaitingPassage')}</small>}
      <div ref={viewport} className="translation-live-reader" tabIndex={0} role="region"
        aria-label={t('translation.progress.draftTitle')} aria-busy={needsPage && !failed}>
        {rows.map((block, row) => <DraftPassage key={row} block={block} reveal={Boolean(block.reveal && row >= openedAt)} />)}
      </div>
    </AppDialog>}
  </>
}
