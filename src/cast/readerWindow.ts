// Builds the text windows the Papercut receiver shows on the TV
// (protocol: docs/chromecast-casting.md, "Custom Namespace Protocol").
import { findPlaybackChunk } from '../tts/playback/playbackTimeline'

/** One chunk as the receiver needs it: global index, timing, display text. */
export interface ReaderChunk {
  i: number
  startSec: number
  durationSec: number
  text: string
}

export interface ReaderBook {
  session: string
  audioDurationSec: number
  chunks: readonly ReaderChunk[]
}

/** The app theme the TV mirrors: same layout, light or dark colours. */
export type ReaderTheme = 'light' | 'dark'

const WINDOW_CHUNKS = 30
// Headroom under the Cast 64 KB message limit for the envelope and JSON escaping.
const WINDOW_BYTES = 48 * 1024
// One chunk never gets more than this, so a huge paragraph cannot starve the window.
const CHUNK_BYTES = 8 * 1024

const utf8 = new TextEncoder()
const bytes = (text: string) => utf8.encode(text).length

/** Shortens `text` to at most `limit` UTF-8 bytes, ending with an ellipsis. Display only. */
function clip(text: string, limit: number): string {
  if (bytes(text) <= limit) {
    return text
  }
  let end = Math.min(text.length, limit)
  while (end > 0 && bytes(text.slice(0, end)) > limit - 3) {
    end = Math.floor(end * 0.9)
  }
  return `${text.slice(0, end).trimEnd()}…`
}

/** Index of the chunk playing at `seconds`, for answering an `atSec` request. */
export function chunkIndexAt(book: ReaderBook, seconds: number): number {
  return findPlaybackChunk(book, seconds)?.i ?? 0
}

/**
 * Serializes the window of up to 30 chunks starting at `from`, stopping early so
 * the message stays under 48 KB. Always includes at least the first chunk.
 * Carries the app's `theme` so the TV matches it.
 *
 * Example: `readerWindow(book, 120)` →
 * `{"v":1,"type":"window","session":"…","total":412,"from":120,"theme":"dark","chunks":[{"i":120,…}]}`
 */
export function readerWindow(book: ReaderBook, from: number, theme: ReaderTheme = 'dark'): string {
  const start = Math.min(Math.max(0, Math.floor(from)), Math.max(0, book.chunks.length - 1))
  const envelope = {
    v: 1,
    type: 'window',
    session: book.session,
    total: book.chunks.length,
    from: start,
    theme,
  }
  const chunks: ReaderChunk[] = []
  let size = bytes(JSON.stringify({
    ...envelope,
    chunks: [],
  }))
  for (const chunk of book.chunks.slice(start, start + WINDOW_CHUNKS)) {
    const entry = {
      ...chunk,
      text: clip(chunk.text, CHUNK_BYTES),
    }
    const added = bytes(JSON.stringify(entry)) + 1
    if (chunks.length > 0 && size + added > WINDOW_BYTES) {
      break
    }
    chunks.push(entry)
    size += added
  }
  return JSON.stringify({
    ...envelope,
    chunks,
  })
}
