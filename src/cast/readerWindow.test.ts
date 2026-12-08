import {
  describe,
  expect,
  it,
} from 'vitest'
import {
  chunkIndexAt,
  readerWindow,
  type ReaderBook,
} from './readerWindow'

const book = (count: number, text = (i: number) => `Chunk ${i}`): ReaderBook => ({
  session: 'abc',
  audioDurationSec: count * 2,
  chunks: Array.from({ length: count }, (_, i) => ({
    i,
    startSec: i * 2,
    durationSec: 2,
    text: text(i),
  })),
})

describe('reader windows', () => {
  it('sends up to 30 chunks from the requested one, clamped to the book', () => {
    const window = JSON.parse(readerWindow(book(100), 40))
    expect(window).toMatchObject({
      v: 1,
      type: 'window',
      session: 'abc',
      total: 100,
      from: 40,
    })
    expect(window.chunks.map((c: { i: number }) => c.i)).toEqual(Array.from({ length: 30 }, (_, n) => 40 + n))
    expect(JSON.parse(readerWindow(book(100), 98)).chunks).toHaveLength(2)
    expect(JSON.parse(readerWindow(book(5), -3)).from).toBe(0)
    expect(JSON.parse(readerWindow(book(5), 99)).from).toBe(4)
  })

  it('stays under 48 KB and clips a huge chunk for display only', () => {
    const big = book(30, () => 'ب'.repeat(10_000))
    const message = readerWindow(big, 0)
    expect(new TextEncoder().encode(message).length).toBeLessThanOrEqual(48 * 1024)
    const chunks = JSON.parse(message).chunks
    expect(chunks.length).toBeGreaterThan(0)
    expect(chunks[0].text.endsWith('…')).toBe(true)
    expect(new TextEncoder().encode(chunks[0].text).length).toBeLessThanOrEqual(8 * 1024)
  })

  it('maps a playback time to the chunk being read', () => {
    expect(chunkIndexAt(book(10), 7.5)).toBe(3)
    expect(chunkIndexAt(book(10), 999)).toBe(9)
    expect(chunkIndexAt(book(0), 3)).toBe(0)
  })
})
