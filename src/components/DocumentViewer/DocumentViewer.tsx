import { BookIcon, DocumentIcon, SearchIcon } from '../icons'
import {
  useState,
  useRef,
  useEffect,
  useCallback,
  useEffectEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { resolveViewer } from '../../viewers/registry'
import type {
  AudioFollowPolicy,
  OutlineEntry,
  ViewerBookmarkApi,
  ViewerFindApi,
  ViewerTextTargetApi,
} from '../../viewers/types'
import { FindBar } from '../FindBar/FindBar'
import { ScrollTopButton } from '../ScrollTopButton/ScrollTopButton'
import { ReaderSettings } from '../ReaderSettings/ReaderSettings'
import { useReaderSettings } from '../ReaderSettings/useReaderSettings'
import { ExternalLinkPrompt } from '../ExternalLinkPrompt/ExternalLinkPrompt'
import { isUploadedHtmlDocumentUrl } from '../../uploads/DocumentUploads'
import { isUserUploadUrl } from '../../tts/storage/UserUploads'
import { useHtmlOutline } from './useHtmlOutline'
import { DocumentOutline } from './DocumentOutline'
import { ReaderBookmarkButton } from './ReaderBookmarkButton'
import {
  getExternalLinkUrl,
  getInternalDocumentHash,
} from './linkUtils'
import { useFindInPage } from '../../hooks/useFindInPage'
import { useReaderBookmark } from '../../hooks/useReaderBookmark'
import { useTtsHighlight } from '../../tts/hooks/useTtsHighlight'
import { bindSelectionIntent } from '../../tts/playAnywhere/selectionTarget'
import { bindReaderBrowse } from '../../tts/playAnywhere/readerBrowse'
import { readerTextViewport } from '../../tts/playAnywhere/htmlTextTarget'
import type { SearchOpenTarget } from '../../types/search'
import type { TtsChunk } from '../../tts/types'
import { openExternalUrl } from '../../utils/openExternalUrl'
import {
  isFullscreenToolbarTap,
  type PointerPosition,
} from './fullscreenToolbar'
import {
  clearSearchTargetHighlight,
  decodeReaderHash,
  highlightFirstSearchTarget,
  highlightSearchTarget,
  readerBlockPath,
  readerPassagePath,
  readerSectionSelector,
  readerScrollBehavior,
  scrollToReaderElement,
  scrollToReaderRange,
} from './readerTarget'
import './DocumentViewer.css'

const FLOATING_READER_ACTION_SCROLL_Y = 180
const PDF_FULLSCREEN_TOOLBAR_HIDE_MS = 3000
const PDF_FULLSCREEN_POINTER_THROTTLE_MS = 400

interface TtsHighlightOptions {
  enabled: boolean
  currentChunkIndex: number | null
  chunks: TtsChunk[]
  allowDomFallback?: boolean
  currentChunkTime?: number
  currentChunkDuration?: number
  isPlaying?: boolean
  wordHighlightEnabled?: boolean
}

interface DocumentViewerProps {
  url: string
  format?: string
  content: string
  outline?: OutlineEntry[]
  className?: string
  appControls?: ReactNode
  onReturnToDraft?: () => void
  onViewOriginal?: (path?: string) => void
  isTranslationDraft?: boolean
  readerNotice?: ReactNode
  onExportPdf?: () => void
  headerControls?: ReactNode
  beforeDocument?: ReactNode
  floatingControls?: ReactNode
  audioFollowPolicy?: AudioFollowPolicy
  onSelectionIntent?: { snapshot: () => void;
    invalidate: () => void }
  onReaderBrowse?: () => void
  ttsHighlight?: TtsHighlightOptions
  searchTarget?: SearchOpenTarget | null
  onOpenPdfSource?: (id: string, pageIndex: number) => void
  restoreBookmark?: boolean
  loading?: boolean
  /** Restore-flagged open: the viewer mounts hidden behind the restoring surface. */
  restoringDocument?: boolean
  onRestoringDocumentComplete?: () => void
  loadError?: string
  onClose: () => void
  onTextTargetApiChange?: (api: ViewerTextTargetApi | null) => void
}

export function DocumentViewer({
  url,
  format,
  content,
  outline,
  className = '',
  appControls,
  isTranslationDraft = false,
  readerNotice,
  onViewOriginal,
  onReturnToDraft,
  headerControls,
  onExportPdf,
  beforeDocument,
  floatingControls,
  ttsHighlight,
  audioFollowPolicy,
  onReaderBrowse,
  onSelectionIntent,
  searchTarget,
  onOpenPdfSource,
  restoreBookmark = false,
  loading = false,
  restoringDocument = false,
  onRestoringDocumentComplete,
  loadError,
  onClose,
  onTextTargetApiChange,
}: DocumentViewerProps) {
  const { t } = useTranslation()
  const readerShellRef = useRef<HTMLDivElement | null>(null)
  const clickedPassage = useRef<Element | null>(null)
  const readerRef = useRef<HTMLElement | null>(null)
  const fullscreenToolbarTimerRef = useRef<number | null>(null)
  const fullscreenPointerActivityRef = useRef(0)
  const fullscreenTouchStartRef = useRef<(PointerPosition & { id: number }) | null>(null)
  const plugin = resolveViewer(url, format)
  const importedAudio = isUserUploadUrl(url)
  const publisherOutline = format === 'epub' || (importedAudio && Boolean(outline?.length))
  const headingUpload = (format === 'html' || format === 'markdown') && isUploadedHtmlDocumentUrl(url)
  const collectHeadings = !loading && !loadError && !publisherOutline && (headingUpload || importedAudio)
  const htmlOutline = useHtmlOutline(collectHeadings ? url : undefined, content, importedAudio)
  const readerOutline = publisherOutline ? outline : htmlOutline.entries
  const getTextTargetViewport = useCallback(() => {
    const shell = readerShellRef.current
    return shell ? readerTextViewport(shell) : null
  }, [])
  const [viewerBookmarkApi, setViewerBookmarkApi] = useState<ViewerBookmarkApi | null>(null)
  const [viewerFindApi, setViewerFindApi] = useState<ViewerFindApi | null>(null)
  const [viewerToolbarTarget, setViewerToolbarTarget] = useState<HTMLDivElement | null>(null)
  const [pdfFullscreen, setPdfFullscreen] = useState(false)
  const [pdfToolbarVisible, setPdfToolbarVisible] = useState(true)
  const [showScrollTop, setShowScrollTop] = useState(false)
  const canViewOriginal = Boolean(onViewOriginal)
  const openReviewOriginal = useEffectEvent((body: Element, block: Element) => {
    onViewOriginal?.(readerBlockPath(body, block))
  })
  useEffect(() => {
    if (!isTranslationDraft || loading || loadError) return
    const body = readerRef.current?.querySelector('.document-html-content')
    if (!body) return
    const controls = Array.from(body.querySelectorAll('[data-papercut-formatting-review]'), block => {
      // A distinct sibling tag leaves source text and nth-of-type passage paths intact.
      const title = document.createElement('papercut-review-tools')
      title.dataset.papercutTranslationReview = 'label'
      title.lang = document.documentElement.lang
      title.dir = document.documentElement.dir || 'auto'
      const footer = title.cloneNode(false) as HTMLElement
      title.className = 'review-card-title'
      footer.className = 'review-card-footer'
      title.textContent = t(block.getAttribute('data-papercut-formatting-review') === 'simplified'
        ? 'translation.documents.simplifiedFormatting' : 'translation.documents.formattingNeedsReview')
      block.before(title)
      if (canViewOriginal) {
        const button = document.createElement('button')
        button.type = 'button'
        button.textContent = t('translation.documents.viewOriginal')
        button.onclick = () => openReviewOriginal(body, block)
        footer.append(button)
      }
      block.after(footer)
      return [title, footer]
    })
    return () => controls.forEach(([title, footer]) => {
      title.remove()
      footer.remove()
    })
  }, [canViewOriginal, content, isTranslationDraft, loadError, loading, t, url])
  const hasComparisonAction = Boolean(onViewOriginal || onReturnToDraft)
  useEffect(() => {
    const shell = readerShellRef.current
    const actions = shell?.querySelector<HTMLElement>('.reader-floating-actions')
    if (!shell || !actions) {
      return
    }
    // Enlarged text can wrap the capsule; keep bookmark feedback above its measured height.
    const fit = () => shell.style.setProperty('--reader-actions-height', actions.getBoundingClientRect().height + 'px')
    fit()
    const resize = typeof ResizeObserver === 'function' ? new ResizeObserver(fit) : null
    resize?.observe(actions)
    return () => {
      resize?.disconnect()
      shell.style.removeProperty('--reader-actions-height')
    }
  }, [showScrollTop, hasComparisonAction])
  const [pendingExternalUrl, setPendingExternalUrl] = useState<string | null>(null)
  const [externalLinkError, setExternalLinkError] = useState('')
  const { applyingFontFamily, readerSettingsStyle, readerSettingsProps } = useReaderSettings()
  const {
    bookmarkNotice,
    canUndoBookmarkChange,
    dismissBookmarkNotice,
    hasBookmark,
    isAtBookmark,
    restoringBookmark,
    moveBookmark,
    removeBookmark,
    restoreBookmark: returnToBookmark,
    saveBookmark,
    undoBookmarkChange,
  } = useReaderBookmark(url, {
    enabled: !loading &&
      !loadError &&
      Boolean(viewerBookmarkApi),
    restoreOnOpen: restoreBookmark,
    viewerApi: viewerBookmarkApi,
    onRestoringDocumentComplete,
  })

  const {
    showFind,
    findQuery,
    findMatchCount,
    findCurrentIndex,
    findInputRef,
    handleFind,
    findNext,
    findPrev,
    closeFind,
    setShowFind,
    handleViewerFindResult,
  } = useFindInPage(readerRef, viewerFindApi, content)

  useEffect(() => {
    const shell = readerShellRef.current
    if (shell && onReaderBrowse && audioFollowPolicy?.active !== false) {
      return bindReaderBrowse(shell, onReaderBrowse)
    }
  }, [audioFollowPolicy?.active, onReaderBrowse, url])

  useEffect(() => {
    const shell = readerShellRef.current
    if (!shell || !onSelectionIntent) {
      return
    }
    return bindSelectionIntent(shell, onSelectionIntent)
  }, [onSelectionIntent, url])

  useTtsHighlight(readerRef, ttsHighlight
    ? {
      ...ttsHighlight,
      audioFollowPolicy,
      enabled: ttsHighlight.enabled && plugin.id !== 'pdf',
    }
    : {
      enabled: false,
      currentChunkIndex: null,
      chunks: [],
    })

  const pdfTtsHighlightSpans = plugin.id === 'pdf' &&
    ttsHighlight?.enabled &&
    ttsHighlight.currentChunkIndex !== null
    ? ttsHighlight.chunks[ttsHighlight.currentChunkIndex]?.pdfSourceSpans
    : undefined

  const togglePdfFullscreen = useCallback(() => {
    const shell = readerShellRef.current
    if (!shell) {
      return
    }
    const doc = shell.ownerDocument
    const next = !pdfFullscreen

    setShowFind(false)
    if (next) {
      setPdfToolbarVisible(true)
    }
    setPdfFullscreen(next)
    if (next && typeof shell.requestFullscreen === 'function') {
      // Keep the CSS reading mode when a mobile WebView rejects native fullscreen.
      void shell.requestFullscreen().catch(() => {})
    } else if (!next && doc.fullscreenElement && typeof doc.exitFullscreen === 'function') {
      void doc.exitFullscreen().catch(() => {})
    }
  }, [pdfFullscreen, setShowFind])

  const clearFullscreenToolbarTimer = useCallback(() => {
    if (fullscreenToolbarTimerRef.current === null) {
      return
    }
    window.clearTimeout(fullscreenToolbarTimerRef.current)
    fullscreenToolbarTimerRef.current = null
  }, [])

  const scheduleFullscreenToolbarHide = useCallback(() => {
    clearFullscreenToolbarTimer()
    if (!pdfFullscreen) {
      return
    }

    const hideWhenIdle = () => {
      const toolbar = viewerToolbarTarget
      const finePointerHover = window.matchMedia('(hover: hover) and (pointer: fine)').matches &&
        toolbar?.matches(':hover')
      const menuOpen = toolbar?.querySelector('[aria-expanded="true"]')
      const activeElement = toolbar?.ownerDocument.activeElement
      const toolbarFocused = Boolean(activeElement && toolbar?.contains(activeElement))
      if (finePointerHover || toolbarFocused || menuOpen) {
        fullscreenToolbarTimerRef.current = window.setTimeout(hideWhenIdle, 1000)
        return
      }
      fullscreenToolbarTimerRef.current = null
      setPdfToolbarVisible(false)
    }

    fullscreenToolbarTimerRef.current = window.setTimeout(
      hideWhenIdle,
      PDF_FULLSCREEN_TOOLBAR_HIDE_MS,
    )
  }, [clearFullscreenToolbarTimer, pdfFullscreen, viewerToolbarTarget])

  const revealFullscreenToolbar = useCallback(() => {
    if (!pdfFullscreen) {
      return
    }
    setPdfToolbarVisible(true)
    scheduleFullscreenToolbarHide()
  }, [pdfFullscreen, scheduleFullscreenToolbarHide])

  useEffect(() => {
    if (pdfFullscreen) {
      scheduleFullscreenToolbarHide()
    } else {
      clearFullscreenToolbarTimer()
    }
    return clearFullscreenToolbarTimer
  }, [clearFullscreenToolbarTimer, pdfFullscreen, scheduleFullscreenToolbarHide])

  const handleFullscreenPointerDown = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (!pdfFullscreen || event.pointerType === 'mouse') {
      return
    }
    fullscreenTouchStartRef.current = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
    }
  }, [pdfFullscreen])

  const handleFullscreenPointerMove = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (!pdfFullscreen || event.pointerType !== 'mouse') {
      return
    }
    const now = performance.now()
    if (now - fullscreenPointerActivityRef.current < PDF_FULLSCREEN_POINTER_THROTTLE_MS) {
      return
    }
    fullscreenPointerActivityRef.current = now
    revealFullscreenToolbar()
  }, [pdfFullscreen, revealFullscreenToolbar])

  const handleFullscreenPointerUp = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    const start = fullscreenTouchStartRef.current
    fullscreenTouchStartRef.current = null
    if (!pdfFullscreen || event.pointerType === 'mouse' || start?.id !== event.pointerId) {
      return
    }
    if (!isFullscreenToolbarTap(start, {
      x: event.clientX,
      y: event.clientY,
    })) {
      return
    }

    const target = event.target
    if (target instanceof Element && target.closest('button, a, input, select, [role="button"], [role="menu"]')) {
      return
    }
    const selection = event.currentTarget.ownerDocument.getSelection()
    if (selection && !selection.isCollapsed) {
      return
    }

    if (pdfToolbarVisible) {
      setPdfToolbarVisible(false)
      clearFullscreenToolbarTimer()
    } else {
      setPdfToolbarVisible(true)
      scheduleFullscreenToolbarHide()
    }
  }, [
    clearFullscreenToolbarTimer,
    pdfFullscreen,
    pdfToolbarVisible,
    scheduleFullscreenToolbarHide,
  ])

  useEffect(() => {
    if (plugin.id !== 'pdf') {
      return
    }
    const shell = readerShellRef.current
    if (!shell) {
      return
    }
    const doc = shell.ownerDocument
    const handleFullscreenChange = () => {
      if (doc.fullscreenElement !== shell) {
        setPdfFullscreen(false)
      }
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !doc.fullscreenElement) {
        setPdfFullscreen(false)
      }
      if (event.key === 'Tab' && pdfFullscreen) {
        revealFullscreenToolbar()
      }
    }

    doc.addEventListener('fullscreenchange', handleFullscreenChange)
    doc.addEventListener('keydown', handleKeyDown)
    return () => {
      doc.removeEventListener('fullscreenchange', handleFullscreenChange)
      doc.removeEventListener('keydown', handleKeyDown)
    }
  }, [pdfFullscreen, plugin.id, revealFullscreenToolbar])

  useEffect(() => {
    if (plugin.id !== 'pdf') {
      return
    }
    const shell = readerShellRef.current
    if (!shell) {
      return
    }
    const doc = shell.ownerDocument
    return () => {
      if (doc.fullscreenElement === shell && typeof doc.exitFullscreen === 'function') {
        void doc.exitFullscreen().catch(() => {})
      }
    }
  }, [plugin.id])

  // Uploaded HTML/EPUB is already sanitized by the backend and rendered in the
  // app DOM. Handle internal anchors here so ToC/footnote clicks do not mutate
  // the app URL and can account for the fixed document header offset.
  const scrollToHash = useCallback((hash: string) => {
    const root = readerRef.current
    if (!root || !hash.startsWith('#')) {
      return
    }

    const id = decodeReaderHash(hash.slice(1))
    const doc = root.ownerDocument
    const idTarget = doc.getElementById(id)
    const namedTarget = Array.from(doc.getElementsByName(id)).find((node) => root.contains(node))
    const target = idTarget && root.contains(idTarget) ? idTarget : namedTarget
    if (!target) {
      return
    }

    onReaderBrowse?.()
    scrollToReaderElement(target)
    return target
  }, [onReaderBrowse])

  function navigateOutline(target: string) {
    if (publisherOutline) {
      return scrollToHash('#' + target)
    }
    const selector = readerSectionSelector(Number(target))
    const section = importedAudio
      ? htmlOutline.destinations?.[Number(target)]
      : selector && readerRef.current?.querySelector<HTMLElement>(selector)
    if (section) {
      onReaderBrowse?.()
      scrollToReaderElement(section)
      return section
    }
  }

  useEffect(() => {
    if (plugin.id === 'pdf' || loading || loadError || !content || !searchTarget) {
      return
    }

    onReaderBrowse?.()
    if (searchTarget.readerScrollY !== undefined) {
      window.scrollTo({
        top: searchTarget.readerScrollY,
        behavior: 'instant',
      })
      return
    }
    if (searchTarget.readerPassagePath) {
      const passage = readerRef.current?.querySelector('.document-html-content')?.querySelector<HTMLElement>(searchTarget.readerPassagePath)
      if (passage) {
        scrollToReaderElement(passage)
        if (!passage.hasAttribute('tabindex')) passage.tabIndex = -1
        passage.focus({ preventScroll: true })
      }
      return
    }
    let highlightedRoot: HTMLElement | null = null
    const frame = requestAnimationFrame(() => {
      const root = readerRef.current
      if (!root) {
        return
      }
      highlightedRoot = root
      clearSearchTargetHighlight(root)
      const sectionSelector = readerSectionSelector(searchTarget.sectionIndex)
      const section = sectionSelector ? root.querySelector<HTMLElement>(sectionSelector) : null
      const sectionTarget = searchTarget.text
        ? highlightSearchTarget(
          section ?? root,
          searchTarget.text,
          searchTarget.occurrenceIndex ?? 0,
        )
        : null
      // Exact-phrase verification can find a phrase in a different section
      // from SQLite's best broad candidate. Keep the whole-reader fallback for
      // that case instead of scrolling confidently to the wrong block.
      const target = sectionTarget ?? (
        section && searchTarget.text
          ? highlightFirstSearchTarget(root, searchTarget.text)
          : null
      )
      if (target) {
        scrollToReaderRange(target, readerShellRef.current?.querySelector<HTMLElement>('.doc-header') ?? null)
      } else if (section) {
        scrollToReaderElement(section)
      } else if (searchTarget.hash) {
        scrollToHash(searchTarget.hash)
      }
    })

    return () => {
      cancelAnimationFrame(frame)
      if (highlightedRoot) {
        clearSearchTargetHighlight(highlightedRoot)
      }
    }
  }, [content, loadError, loading, onReaderBrowse, plugin.id, scrollToHash, searchTarget, url])

  const followReaderLink = useCallback((href: string) => {
    const sourcePdf = /^#papercut-pdf-([a-f0-9]{64}):([1-9]\d{0,3})$/.exec(href)
    if (sourcePdf) {
      onOpenPdfSource?.(sourcePdf[1], Number(sourcePdf[2]) - 1)
      return
    }
    const internalHash = getInternalDocumentHash(href)
    if (internalHash) {
      scrollToHash(internalHash)
      return
    }

    const externalUrl = getExternalLinkUrl(href)
    if (!externalUrl) return

    setExternalLinkError('')
    setPendingExternalUrl(externalUrl)
  }, [onOpenPdfSource, scrollToHash])

  // Direct rendering makes document links ordinary DOM events again. Internal
  // hash links scroll in-place; everything else asks before leaving the app.
  useEffect(() => {
    const root = readerRef.current
    if (!root) {
      return
    }
    const readerRoot = root

    function handleReaderClick(event: MouseEvent) {
      const target = event.target
      if (!(target instanceof Element)) {
        return
      }
      const link = target.closest('a[href]')
      if (!link || !readerRoot.contains(link)) {
        return
      }

      const href = link.getAttribute('href') ?? ''
      // Imported content never gets browser-default link behavior. Papercut
      // explicitly handles safe hashes and approved external protocols below;
      // malformed or disallowed URLs remain inert even if backend sanitation
      // regresses or an older stored document reaches this reader.
      event.preventDefault()
      followReaderLink(href)
    }

    readerRoot.addEventListener('click', handleReaderClick)
    return () => readerRoot.removeEventListener('click', handleReaderClick)
  }, [content, followReaderLink, url])

  const closeExternalLinkPrompt = useCallback(() => {
    setPendingExternalUrl(null)
    setExternalLinkError('')
  }, [])

  const scrollToTop = useCallback(() => {
    dismissBookmarkNotice()
    onReaderBrowse?.()
    if (plugin.id === 'pdf' && viewerBookmarkApi) {
      viewerBookmarkApi.scrollToTop()
      return
    }
    window.scrollTo({
      top: 0,
      behavior: readerScrollBehavior(),
    })
  }, [dismissBookmarkNotice, onReaderBrowse, plugin.id, viewerBookmarkApi])

  const openPendingExternalUrl = useCallback(async () => {
    if (!pendingExternalUrl) {
      return
    }
    try {
      await openExternalUrl(pendingExternalUrl)
      setPendingExternalUrl(null)
      setExternalLinkError('')
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err)
      console.error('Failed to open external link:', err)
      setExternalLinkError(message)
    }
  }, [pendingExternalUrl])

  useEffect(() => {
    if (plugin.id === 'pdf' && viewerBookmarkApi) {
      const update = () => setShowScrollTop(viewerBookmarkApi.isPastStart())
      update()
      return viewerBookmarkApi.subscribe(update)
    }

    function handleScroll() {
      setShowScrollTop(window.scrollY > FLOATING_READER_ACTION_SCROLL_Y)
    }

    handleScroll()
    window.addEventListener('scroll', handleScroll)
    return () => window.removeEventListener('scroll', handleScroll)
  }, [plugin.id, url, viewerBookmarkApi])

  const ViewerComponent = plugin.Component
  const appClassName = [
    'app',
    'app-reader',
    plugin.id === 'pdf' ? 'app-reader-pdf' : '',
    pdfFullscreen ? 'app-reader-pdf-fullscreen' : '',
    pdfFullscreen && !pdfToolbarVisible ? 'app-reader-pdf-toolbar-hidden' : '',
    className,
  ].filter(Boolean).join(' ')

  return (
    <div
      ref={readerShellRef}
      className={appClassName}
      data-reader-theme={plugin.id !== 'pdf' ? readerSettingsProps.settings.pageTheme : undefined}
      onClickCapture={onViewOriginal ? event => {
        if (event.target instanceof Element && readerRef.current?.contains(event.target)) clickedPassage.current = event.target
      } : undefined}
      onFocusCapture={revealFullscreenToolbar}
      onPointerCancel={() => {
        fullscreenTouchStartRef.current = null
      }}
      onPointerDown={handleFullscreenPointerDown}
      onPointerMove={handleFullscreenPointerMove}
      onPointerUp={handleFullscreenPointerUp}
    >
      {plugin.id !== 'pdf' && <div className="reader-status-area" aria-hidden="true" />}
      <header className="header doc-header">
        <div className="header-left">
          <button className="back-button" onClick={onClose}>
            <svg className="back-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
              <path d="M19 12H5" />
              <path d="m12 19-7-7 7-7" />
            </svg>
            <span className="back-label">{t('reader.back')}</span>
          </button>
        </div>
        <div className="header-right">
          {headerControls && (
            <div className={'header-control-group header-control-group-audio header-controls-slot' + (loading ? ' header-controls-slot-disabled' : '')}>
              {headerControls}
            </div>
          )}
          <div className="header-control-group header-control-group-reader">
            {appControls}
            {plugin.id !== 'pdf' && (
              <ReaderSettings disabled={loading} {...readerSettingsProps} />
            )}
            {!loading && !loadError && readerOutline && readerOutline.length > 0 && (
              <DocumentOutline key={url} entries={readerOutline} onNavigate={navigateOutline} />
            )}
            <button
              className="find-btn"
              title={t('reader.find')}
              disabled={loading || Boolean(loadError)}
              onClick={() => {
                setShowFind(true)
                setTimeout(() => findInputRef.current?.focus(), 0)
              }}
            >
              <SearchIcon className="find-icon" />
              <span className="find-label">{t('reader.find')}</span>
            </button>
          </div>
        </div>
        {plugin.id === 'pdf' && !loading && !loadError && (
          <div
            ref={setViewerToolbarTarget}
            className="viewer-toolbar-slot"
          />
        )}
      </header>
      {readerNotice}

      {showFind && (
        <FindBar
          query={findQuery}
          matchCount={findMatchCount}
          currentIndex={findCurrentIndex}
          inputRef={findInputRef}
          onChange={(query) => {
            onReaderBrowse?.()
            handleFind(query)
          }}
          onNext={() => {
            onReaderBrowse?.()
            findNext()
          }}
          onPrev={() => {
            onReaderBrowse?.()
            findPrev()
          }}
          onClose={closeFind}
        />
      )}

      {!pdfFullscreen && beforeDocument}

      <main
        className="document-view"
        style={readerSettingsStyle}
        aria-busy={Boolean(applyingFontFamily) || undefined}
      >
        {loadError ? (
          <div className="document-html-surface document-loading-surface document-load-error" role="alert">
            <strong>{t('reader.unableToOpen')}</strong>
            <span dir="auto">{loadError}</span>
          </div>
        ) : loading ? (
          <div className="document-html-surface document-loading-surface" role="status" aria-live="polite">
            <span className="spinner" aria-hidden="true" />
            <span className="document-loading-message">
              <span>{t('reader.openingDocument')}</span>
              <span className="document-loading-detail">
                {t(format === 'epub' ? 'reader.preparingBook' : 'reader.preparingDocument')}
              </span>
              <span className="document-loading-detail document-loading-detail-slow">
                {t('reader.largeDocumentDelay')}
              </span>
            </span>
          </div>
        ) : (
          <div className={restoringDocument ? 'document-viewer-hidden' : 'document-viewer-shown'}>
            <ViewerComponent
              url={url}
              format={format}
              content={content}
              contentRef={readerRef}
              htmlBodyRef={htmlOutline.bodyRef}
              onExportPdf={onExportPdf}
              toolbarTarget={viewerToolbarTarget}
              searchTarget={searchTarget}
              pdfTtsHighlightSpans={pdfTtsHighlightSpans}
              audioFollowPolicy={audioFollowPolicy}
              onReaderBrowse={onReaderBrowse}
              fullscreen={pdfFullscreen}
              onBookmarkApiChange={setViewerBookmarkApi}
              onFindApiChange={setViewerFindApi}
              onFindResult={handleViewerFindResult}
              onTextTargetApiChange={onTextTargetApiChange}
              getTextTargetViewport={onTextTargetApiChange ? getTextTargetViewport : undefined}
              onFullscreenChange={togglePdfFullscreen}
            />
          </div>
        )}

        {(restoringBookmark || restoringDocument) && !loading && !loadError && (
          <div
            className="document-html-surface document-loading-surface document-restoring-surface"
            role="status"
            aria-live="polite"
          >
            <span className="spinner" aria-hidden="true" />
            <span className="document-loading-message">
              <span>{t('reader.restoringBookmark')}</span>
              <span className="document-loading-detail">
                {t('reader.largeDocumentDelay')}
              </span>
            </span>
          </div>
        )}
      </main>

      {(hasComparisonAction || showScrollTop) && (
        <div className="reader-floating-actions">
          {onReturnToDraft && <button type="button" className="reader-comparison-btn" onClick={onReturnToDraft}>
            <DocumentIcon className="translation-action-icon" />
            {t('translation.documents.returnToDraft')}
          </button>}
          {onViewOriginal && <button type="button" className="reader-comparison-btn"
            title={t('translation.documents.originalPassageHint')}
            onClick={() => {
              const reader = readerRef.current
              const selection = window.getSelection()
              onViewOriginal(reader ? readerPassagePath(reader, selection?.isCollapsed ? null : selection?.anchorNode ?? null, clickedPassage.current) : undefined)
            }}>
            <BookIcon className="translation-action-icon" />
            {t('translation.documents.viewOriginal')}
          </button>}
          {showScrollTop && (
            <>
              {floatingControls}
              <ReaderBookmarkButton
                hasBookmark={hasBookmark}
                isAtBookmark={isAtBookmark}
                onMove={moveBookmark}
                onRemove={removeBookmark}
                onRestore={() => {
                  onReaderBrowse?.()
                  returnToBookmark()
                }}
                onSave={saveBookmark}
              />

              <ScrollTopButton
                visible={showScrollTop}
                onClick={scrollToTop}
              />
            </>
          )}
        </div>
      )}

      {bookmarkNotice && (
        <div className="reader-bookmark-notice" role="status" aria-live="polite">
          <span>{bookmarkNoticeText(bookmarkNotice, t)}</span>
          <div className="reader-bookmark-notice-actions">
            {bookmarkNotice === 'restored' && <button type="button" onClick={scrollToTop}>{t('reader.top')}</button>}
            {canUndoBookmarkChange && (
              <button type="button" onClick={undoBookmarkChange}>{t('reader.undoBookmarkChange')}</button>
            )}
            <button
              type="button"
              className="reader-bookmark-dismiss"
              aria-label={t('reader.dismissBookmarkNotice')}
              onClick={dismissBookmarkNotice}
            >
              <svg viewBox="0 0 20 20" aria-hidden="true" focusable="false">
                <path d="m4 4 12 12M4 16 16 4" />
              </svg>
            </button>
          </div>
        </div>
      )}

      {pendingExternalUrl && (
        <ExternalLinkPrompt
          url={pendingExternalUrl}
          error={externalLinkError}
          onCancel={closeExternalLinkPrompt}
          onOpen={openPendingExternalUrl}
        />
      )}
    </div>
  )
}

function bookmarkNoticeText(
  notice: 'restored' | 'saved' | 'updated' | 'removed' | 'changeUndone',
  t: TFunction,
): string {
  if (notice === 'restored') {
    return t('reader.bookmarkRestored')
  }
  if (notice === 'removed') {
    return t('reader.bookmarkRemoved')
  }
  if (notice === 'changeUndone') {
    return t('reader.bookmarkChangeUndone')
  }
  return notice === 'updated' ? t('reader.bookmarkUpdated') : t('reader.bookmarkSaved')
}
