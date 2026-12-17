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
const windowSize = 3 * pageSize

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

function atBottom(body: HTMLElement) {
  return body.scrollHeight - body.scrollTop - body.clientHeight <= 4
}

// Keep text in normal inline flow so English wraps left to right across lines.
// A shared cursor also keeps the timing continuous across emphasis boundaries.
// After the opening characters, reveal longer passages in groups to cap the
// wait and the number of animated spans, regardless of paragraph length.
function typedText(text: string, cursor: { characters: number;
  groupSize: number }): ReactNode {
  if (!graphemes || !text) {
    return text
  }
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
      if (index > from) {
        append(index)
      }
      step = nextStep
    }
  }
  append(text.length)
  return pieces
}

export const DraftPassage = memo(function DraftPassage({ block, reveal }: { block: LiveDraftBlock;
  reveal: boolean }) {
  const length = reveal ? block.runs.reduce((sum, run) => sum + run.text.length, 0) : 0
  const cursor = {
    characters: 0,
    groupSize: Math.max(1, Math.ceil((length - openingCharacters) / trailingSteps)),
  }
  const { t, i18n } = useTranslation()
  const Tag = passageTags[block.headingLevel ?? 0] ?? 'p'
  const marker = block.listMarker && <><bdi dir="ltr">{block.listMarker}</bdi>{' '}</>
  return <article data-reader-path={block.readerPassagePath}>
    {block.retained && <small className="translation-live-note">{t('translation.progress.retainedPassage', {
      language: formatLanguageLabel(block.language, i18n.resolvedLanguage ?? i18n.language, t),
    })} {block.retentionReason && t(`translation.progress.retentionReasons.${block.retentionReason}`)}</small>}
    {(block.formattingReview || block.simplifiedFormatting) && <small className="translation-live-note">{t(block.simplifiedFormatting ? 'translation.documents.simplifiedFormatting' : 'translation.documents.formattingNeedsReview')}</small>}
    <Tag lang={block.language} dir={block.language === 'en' ? 'ltr' : 'auto'}>{marker}{block.runs.map((run, index) => {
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
      if (run.strikethrough) {
        content = <s>{content}</s>
      }
      if (run.underline) {
        content = <u>{content}</u>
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

/** Page through the draft while keeping the live tail or the reader’s chosen passage in view. */
export function LiveDraftDialog({ jobId, total, active, activityLabel, documentTitle, savedUrl, onCancelTranslation, onOpenSaved }: Props) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const [start, setStart] = useState(0)
  const [earlier, setEarlier] = useState(false)
  const [following, setFollowing] = useState(true)
  const [revealRow, setRevealRow] = useState(-1)
  const pageAnchor = useRef<{ node: Element;
    top: number } | null>(null)
  const scrollAfterPage = useRef<'top' | 'bottom' | null>(null)
  const [capacity, setCapacity] = useState(pageSize)
  const [rows, setRows] = useState<LiveDraftBlock[]>([])
  const observedTotal = useRef(total)
  const arrivalOffset = useRef<number | null>(null)
  const [failed, setFailed] = useState(false)
  const viewport = useRef<HTMLDivElement>(null)
  const scrollPosition = useRef(0)
  const pinnedTop = useRef(0)
  const handedOff = useRef(false)
  const end = Math.min(total, capacity)
  const next = start + rows.length
  const needsPage = earlier || next < end
  const limit = earlier ? Math.min(pageSize, start) : Math.min(pageSize, capacity - next)
  const offset = earlier ? start - limit : next

  function pinToBottom(body: HTMLElement) {
    body.scrollTop = body.scrollHeight
    pinnedTop.current = body.scrollTop
  }

  // A font swap or a resize can change the distance to the bottom without
  // the reader scrolling. Keep following until their scroll offset changes.
  function stillAtLatest(body: HTMLElement) {
    return atBottom(body) || Math.abs(body.scrollTop - pinnedTop.current) <= 1
  }

  useLayoutEffect(() => {
    if (open && viewport.current) {
      viewport.current.scrollTop = scrollPosition.current
    }
  }, [open])

  useLayoutEffect(() => {
    const body = viewport.current
    if (!body) {
      return
    }
    const anchor = pageAnchor.current
    if (anchor?.node.isConnected) {
      body.scrollTop += anchor.node.getBoundingClientRect().top - anchor.top
    } else if (scrollAfterPage.current === 'bottom') {
      pinToBottom(body)
    } else if (scrollAfterPage.current === 'top') {
      body.scrollTop = 0
    }
    pageAnchor.current = null
    scrollAfterPage.current = null
  }, [rows])

  useLayoutEffect(() => {
    const body = viewport.current
    if (!body || !open || !following || typeof ResizeObserver === 'undefined') {
      return
    }
    const observer = new ResizeObserver(() => {
      if (stillAtLatest(body) && window.getSelection()?.isCollapsed) {
        pinToBottom(body)
      }
    })
    observer.observe(body)
    for (const passage of body.children) {
      observer.observe(passage)
    }
    return () => observer.disconnect()
  }, [open, following, rows])

  useLayoutEffect(() => {
    const previous = observedTotal.current
    observedTotal.current = total
    if (!open || !active) {
      arrivalOffset.current = null
    } else if (previous !== total) {
      arrivalOffset.current = previous === next ? previous : null
    }
  }, [total, next, open, active])

  useEffect(() => {
    if (!active || !open || failed || !needsPage) {
      return
    }
    let current = true
    void getLiveDraftPage(jobId, offset, limit).then(page => {
      const body = viewport.current
      if (!current || !body) {
        return
      }
      if (!page.blocks.length) {
        setFailed(true)
        return
      }
      if (earlier) {
        scrollAfterPage.current = 'top'
        setFollowing(false)
        setRows(previous => [...page.blocks, ...previous].slice(0, windowSize))
        setCapacity(Math.min(next, offset + windowSize))
        setStart(offset)
        setEarlier(false)
        return
      }
      const follow = following && stillAtLatest(body) && window.getSelection()?.isCollapsed
      if (follow && body.clientHeight) {
        scrollAfterPage.current = 'bottom'
      }
      setFollowing(Boolean(follow))
      const reveal = follow && arrivalOffset.current === next &&
        !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
      const last = page.blocks.length - 1
      setRevealRow(reveal && !page.blocks[last].retained ? next + last : -1)
      // Keep the live tail bounded. Earlier passages remain available by page.
      const drop = Math.max(0, next + page.blocks.length - start - windowSize)
      if (drop && !follow) {
        const lastDropped = body.children[drop - 1]
        if (!window.getSelection()?.isCollapsed ||
          lastDropped.getBoundingClientRect().bottom > body.getBoundingClientRect().top) {
          setCapacity(next)
          return
        }
        const node = body.children[drop]
        if (node) {
          pageAnchor.current = {
            node,
            top: node.getBoundingClientRect().top,
          }
        }
      }
      setRows(previous => [...previous.slice(drop), ...page.blocks])
      if (drop) {
        setStart(start + drop)
      }
    }).catch(() => {
      if (current) {
        setFailed(true)
      }
    })
    return () => {
      current = false
    }
  }, [jobId, open, active, failed, offset, limit, needsPage, earlier, next, start, following])

  useEffect(() => {
    const last = viewport.current?.lastElementChild
    if (!last || !open || next !== end || end >= total || typeof IntersectionObserver === 'undefined') {
      return
    }
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting) &&
        (next - start < windowSize || window.getSelection()?.isCollapsed)) {
        setCapacity(capacity + pageSize)
      }
    }, {
      root: viewport.current,
      rootMargin: '0px 0px 160px 0px',
    })
    observer.observe(last)
    const recheckSelection = () => {
      observer.unobserve(last)
      observer.observe(last)
    }
    document.addEventListener('selectionchange', recheckSelection)
    return () => {
      observer.disconnect()
      document.removeEventListener('selectionchange', recheckSelection)
    }
  }, [open, next, end, total, capacity, start])

  useEffect(() => {
    if (!open || !savedUrl || active || handedOff.current) {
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
  }, [active, open, savedUrl, rows, onOpenSaved])

  function dismiss() {
    scrollPosition.current = viewport.current?.scrollTop ?? 0
    setOpen(false)
  }

  function jumpToLatest() {
    const body = viewport.current
    if (body) {
      body.focus({ preventScroll: true })
      window.getSelection()?.removeAllRanges()
      pinToBottom(body)
    }
    setFollowing(true)
    setEarlier(false)
    if (total - next >= pageSize) {
      setStart(total - pageSize)
      setRows([])
    }
    setCapacity(Math.max(capacity, total))
  }

  if (!active && !(open && savedUrl)) {
    return null
  }
  return <>
    <button type="button" className="translation-live-trigger" aria-haspopup="dialog"
      onClick={event => {
        event.currentTarget.focus()
        if (following) {
          jumpToLatest()
        }
        setRevealRow(-1)
        setOpen(true)
      }}>{t('translation.progress.liveDraft')}</button>
    {open && <AppDialog title={t('translation.progress.draftTitle')} description={documentTitle}
      className="translation-live-dialog" showCloseButton onCancel={dismiss}
      actions={<>
        {start > 0 && <button type="button" className="translation-live-earlier" disabled={earlier}
          onClick={() => {
            viewport.current?.focus({ preventScroll: true })
            setEarlier(true)
          }}>{t('translation.progress.earlierPassages')}</button>}
        {!following && <button type="button" className="translation-live-jump" aria-label={t('translation.progress.jumpToLatest')}
          title={t('translation.progress.jumpToLatest')} onClick={jumpToLatest}>
          <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M12 3v13m-6-6 6 6 6-6M5 21h14" /></svg>
        </button>}
        <button type="button" className="translation-cancel-btn" onClick={() => {
          void onCancelTranslation()
        }}>
          {t('translation.progress.cancelTranslation')}
        </button>
      </>}>
      {active && activityLabel && <small className="translation-live-activity" role="status">
        <span className="spinner" aria-hidden="true" />{activityLabel}
      </small>}
      {failed && <div className="translation-live-controls" role="status">
        {t('translation.progress.draftLoadFailed')}
        <button type="button" onClick={() => setFailed(false)}>{t('common.retry')}</button>
      </div>}
      {!total && <small>{t('translation.progress.awaitingPassage')}</small>}
      <div ref={viewport} className="translation-live-reader" tabIndex={0} role="region"
        onScroll={event => {
          const body = event.currentTarget
          setFollowing(following ? stillAtLatest(body) : next >= total && atBottom(body))
        }}
        aria-label={t('translation.progress.draftTitle')} aria-busy={needsPage && !failed}>
        {rows.map((block, row) => <DraftPassage key={start + row} block={block} reveal={start + row === revealRow} />)}
      </div>
    </AppDialog>}
  </>
}
