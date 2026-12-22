import {
  useEffect,
  useRef,
  useState,
} from 'react'
import type { DocumentInfo } from '../../types/search'
import { getUploadedDocumentCover } from '../../uploads/DocumentUploads'
import { BookmarkIndicator } from '../BookmarkIndicator/BookmarkIndicator'

export function BookCard({
  doc,
  hasBookmark,
  hasSavedAudio,
  opening,
  disabled,
  bookmarkLabel,
  openingLabel,
  savedAudioLabel,
  textRecognitionRequiredLabel,
  onOpen,
}: {
  doc: DocumentInfo
  hasBookmark: boolean
  hasSavedAudio: boolean
  opening: boolean
  disabled: boolean
  bookmarkLabel: string
  openingLabel: string
  savedAudioLabel: string
  textRecognitionRequiredLabel: string
  onOpen: (url: string) => void
}) {
  const placeholderClass = `library-book-cover placeholder-${titleColor(doc.title)}`
  const coverRef = useRef<HTMLSpanElement>(null)
  const [cover, setCover] = useState<string | null>(null)

  // Avoid decoding every retained cover in a large library; nearby cards load
  // shortly before scrolling brings them into view.
  useEffect(() => {
    if (doc.source !== 'upload' || !doc.coverMediaType) {
      return
    }
    let cancelled = false
    const load = () => {
      void getUploadedDocumentCover(doc.url)
        .then((value) => {
          if (!cancelled) {
            setCover(value)
          }
        })
        .catch(() => undefined)
    }
    if (!('IntersectionObserver' in window)) {
      load()
      return () => {
        cancelled = true
      }
    }
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) {
        return
      }
      observer.disconnect()
      load()
    }, { rootMargin: '200px' })
    if (coverRef.current) {
      observer.observe(coverRef.current)
    }
    return () => {
      cancelled = true
      observer.disconnect()
    }
  }, [doc.coverMediaType, doc.source, doc.url])

  return (
    <div className={opening ? 'library-book-card opening' : 'library-book-card'}>
      <button
        type="button"
        className="library-book-open"
        disabled={disabled}
        aria-label={opening ? openingLabel : doc.title}
        onClick={() => onOpen(doc.url)}
      >
        <span ref={coverRef} className={placeholderClass}>
          {cover
            ? <img className="library-book-cover-image" src={cover} alt="" decoding="async" />
            : <bdi>{doc.title}</bdi>}
          {hasSavedAudio && (
            <span
              className="library-book-audio"
              aria-label={savedAudioLabel}
              title={savedAudioLabel}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
                <path d="M4 13v-1a8 8 0 0 1 16 0v1M6.5 12.5H5.75A1.75 1.75 0 0 0 4 14.25v3A1.75 1.75 0 0 0 5.75 19h.75zM17.5 12.5h.75A1.75 1.75 0 0 1 20 14.25v3A1.75 1.75 0 0 1 18.25 19h-.75z" />
              </svg>
            </span>
          )}
          {hasBookmark && (
            <BookmarkIndicator
              className="bookmark-indicator-cover"
              label={bookmarkLabel}
            />
          )}
        </span>
        <bdi className="library-book-title">{doc.title}</bdi>
      </button>
      <span className="library-book-footer">
        <span className="library-book-format">
          {opening ? openingLabel : (doc.format ?? 'EPUB').toUpperCase()}
        </span>
        {doc.textStatus === 'recognition-required' && (
          <span className="library-book-text-status">
            {textRecognitionRequiredLabel}
          </span>
        )}
      </span>
    </div>
  )
}

function titleColor(title: string): number {
  let hash = 0
  for (const character of title) {
    hash = (hash * 31 + character.codePointAt(0)!) >>> 0
  }
  return hash % 6
}
