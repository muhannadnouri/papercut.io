// Dependency-free on purpose: site/build.mjs strips the types from this file to
// generate the Cast receiver's timeline.js, so the TV and the app share one copy.
// Keep it free of imports and of TypeScript-only runtime syntax (enums, namespaces).

/** Where one chunk sits on the stitched audiobook track, in seconds. */
export interface ChunkTiming {
  startSec: number
  durationSec: number
}

/** A stitched track's chunk table: chunks are contiguous and sorted by `startSec`. */
export interface PlaybackTimeline<T extends ChunkTiming> {
  audioDurationSec: number
  chunks: readonly T[]
}

/**
 * Find the chunk that owns a playback timestamp, in O(log n) so polling stays cheap
 * on audiobooks with thousands of chunks.
 *
 * A chunk owns `[startSec, nextChunk.startSec)`; the last chunk owns everything up
 * to the track end. Times before the first chunk or past the end clamp to the first
 * or last chunk, because players can report slightly out-of-range positions while
 * seeking or ending. Returns `null` only for an empty table.
 *
 * Example: chunks starting at 0 s, 4.2 s and 9.8 s → `findPlaybackChunk(t, 5)` is the
 * second chunk; `findPlaybackChunk(t, -1)` is the first.
 */
export function findPlaybackChunk<T extends ChunkTiming>(
  playback: PlaybackTimeline<T>,
  currentTime: number,
): T | null {
  const chunks = playback.chunks
  if (chunks.length === 0) {
    return null
  }

  let low = 0
  let high = chunks.length - 1
  while (low <= high) {
    const middle = Math.floor((low + high) / 2)
    const chunk = chunks[middle]
    const nextStart = chunks[middle + 1]?.startSec ?? playback.audioDurationSec
    if (currentTime < chunk.startSec) {
      high = middle - 1
    } else if (currentTime >= nextStart && middle < chunks.length - 1) {
      low = middle + 1
    } else {
      return chunk
    }
  }

  return currentTime < chunks[0].startSec ? chunks[0] : chunks[chunks.length - 1]
}

/**
 * Track position for starting partway into a chunk, e.g. resuming at 40% of a 5 s
 * chunk that starts at 10 s → 12 s. Capped 50 ms before the chunk end so a seek never
 * lands on the next chunk's boundary and shows the wrong chunk as current.
 */
export function chunkSeekSeconds(
  timing: ChunkTiming,
  fraction: number,
): number {
  return timing.startSec + Math.min(
    fraction * timing.durationSec,
    Math.max(timing.durationSec - 0.05, 0),
  )
}
