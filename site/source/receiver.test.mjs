// @vitest-environment jsdom
// Runs the real Cast receiver page against a fake Cast framework: what it shows,
// what it ignores, and when it asks the app for more text.
import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import {
  afterEach,
  beforeEach,
  expect,
  test,
  vi,
} from 'vitest'

import { installFakeCast } from './fakeCastReceiver.mjs'

// jsdom swaps the global URL, so resolve the page as a path.
const page = fileURLToPath(import.meta.resolve('../cast/receiver/index.html'))
const $ = (id) => document.getElementById(id)
let fake

/** A v1 window of one-second chunks `from`..`to` (inclusive) in a `total`-chunk book. */
function window_(from, to, { session = 's1', total = to + 1, text = (i) => `Chunk ${i}`, ...look } = {}) {
  const chunks = []
  for (let i = from; i <= to; i += 1) {
    chunks.push({
      i,
      startSec: i,
      durationSec: 1,
      text: text(i),
    })
  }
  return {
    v: 1,
    type: 'window',
    session,
    total,
    from,
    chunks,
    ...look,
  }
}

/** Moves the audio clock to `seconds` and lets one receiver tick run. */
async function playAt(seconds) {
  fake.time = seconds
  await vi.advanceTimersByTimeAsync(50)
}

beforeEach(async () => {
  vi.useFakeTimers()
  vi.resetModules()
  const html = await readFile(page, 'utf8')
  document.body.innerHTML = /<body[^>]*>([\s\S]*)<\/body>/.exec(html)[1]
  fake = installFakeCast(window)
  await import('../cast/receiver/receiver.js')
  await vi.advanceTimersByTimeAsync(0)
  fake.load('A Book', 1000)
})

afterEach(() => {
  vi.clearAllTimers()
  vi.useRealTimers()
})

test('shows the chunk the audio is in between its neighbours, as plain text, in the sent look', async () => {
  fake.deliver(window_(0, 2, {
    text: (i) => ['One', '<img src=x onerror=alert(1)>', 'Three'][i],
    theme: 'light',
    wave: 'off',
  }))
  await playAt(1.5)
  expect($('title').textContent).toBe('A Book')
  expect([$('previous').textContent, $('current').textContent, $('next').textContent])
    .toEqual(['One', '<img src=x onerror=alert(1)>', 'Three'])
  expect(document.querySelector('#stage img')).toBeNull()
  expect(document.body.dataset).toMatchObject({
    theme: 'light',
    wave: 'off',
  })
})

test('ignores malformed windows and, once a session is fixed, windows from any other', async () => {
  for (const bad of [
    {
      ...window_(0, 2),
      v: 2,
    },
    {
      ...window_(0, 2),
      theme: 'neon',
    },
    {
      ...window_(0, 2),
      total: 1,
    },
    {
      ...window_(0, 2),
      chunks: [{
        i: 0,
        startSec: 0,
        durationSec: 1,
      }],
    },
    {
      ...window_(0, 2),
      session: 'x'.repeat(65),
    },
    null,
  ]) {
    fake.deliver(bad)
  }
  await playAt(0.5)
  expect($('current').textContent).toBe('')
  expect(fake.sent).toEqual([])

  fake.deliver(window_(0, 2))
  fake.deliver(window_(0, 2, {
    session: 's2',
    text: () => 'Intruder',
  }))
  await playAt(1.5)
  expect($('current').textContent).toBe('Chunk 1')
})

test('asks for the next window when text runs low and by time after a seek, without repeating itself', async () => {
  fake.deliver(window_(0, 9, { total: 100 }))
  await playAt(6.5)
  expect(fake.sent).toEqual([{
    v: 1,
    type: 'need',
    session: 's1',
    from: 10,
  }])
  await playAt(6.6)
  expect(fake.sent).toHaveLength(1)
  await playAt(500)
  expect(fake.sent.at(-1)).toEqual({
    v: 1,
    type: 'need',
    session: 's1',
    atSec: 500,
  })
})

test('fills a missing neighbour as soon as the window that holds it arrives', async () => {
  fake.deliver(window_(0, 9, { total: 100 }))
  await playAt(9.5)
  expect($('next').textContent).toBe('')
  fake.deliver(window_(10, 19, { total: 100 }))
  expect([$('previous').textContent, $('current').textContent, $('next').textContent])
    .toEqual(['Chunk 8', 'Chunk 9', 'Chunk 10'])
})

test('keeps only the chunks near the playing one', async () => {
  fake.deliver(window_(0, 199, { total: 1000 }))
  await playAt(60.5)
  expect($('current').textContent).toBe('Chunk 60')
  await playAt(61.5)
  expect($('current').textContent).toBe('Chunk 60')
  expect(fake.sent.at(-1)).toMatchObject({ atSec: 61.5 })
})

test('a new LOAD forgets the old book and accepts a new session', async () => {
  fake.deliver(window_(0, 2))
  await playAt(1.5)
  fake.load('Next Book', 1000)
  expect([$('title').textContent, $('current').textContent]).toEqual(['Next Book', ''])
  fake.deliver(window_(0, 2, {
    session: 's2',
    text: (i) => `New ${i}`,
  }))
  await playAt(1.5)
  expect($('current').textContent).toBe('New 1')
})

const media = () => ({
  contentUrl: 'http://tv/book.wav',
  customData: {
    id: 'b1',
    offset: 0,
    duration: 1000,
  },
})

test('swaps to a section in memory where the stream was, then needs no app', async () => {
  fake.interceptor({ media: media() })
  fake.sent.length = 0
  Object.assign(fake, {
    state: 'PAUSED',
    time: 605,
  })
  const message = {
    v: 1,
    type: 'hold',
    hold: 'token',
    id: 'b1',
    offset: 300,
    length: 400,
    duration: 1000,
    audio: 'http://tv/section.ogg',
    text: 'http://tv/section.json',
  }
  const send = async (change = {}) => {
    fake.deliver({
      ...message,
      ...change,
    })
    await vi.advanceTimersByTimeAsync(0)
    await vi.waitFor(() => expect(fetch).toHaveBeenCalled())
    await vi.advanceTimersByTimeAsync(20)
  }
  vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')))
  await send()
  expect(fake.loaded).toBeNull()

  const text = window_(0, 299, { session: 's2' })
  vi.stubGlobal('fetch', vi.fn(async (url) => new Response(url.endsWith('json') ? JSON.stringify(text) : 'audio')))
  URL.createObjectURL = () => 'blob:held'
  URL.revokeObjectURL = () => {}
  await send({ id: 'another book' })
  await send({ offset: 900 })
  await send({ length: 305 })
  // The app's look changed after it made the section.
  document.body.dataset.theme = 'light'
  expect(fake.loaded).toBeNull()
  await send()
  await vi.waitFor(() => expect(fake.loaded).toMatchObject({
    currentTime: 305,
    autoplay: false,
    playbackRate: 1.5,
    media: {
      contentUrl: 'blob:held',
      customData: {
        hold: 'token',
        offset: 300,
      },
    },
  }))
  vi.unstubAllGlobals()
  expect(document.body.dataset.theme).toBe('light')
  fake.emit('loadcomplete')
  // Far apart, past one window's reach: held, so nothing is asked of the app, and a
  // look change (from an app that does not know the session) drops nothing.
  for (const [at, theme] of [[10.5, 'light'], [290.5, 'dark'], [10.5, 'dark']]) {
    fake.deliver({
      v: 1,
      type: 'look',
      theme,
      wave: 'off',
    })
    expect(document.body.dataset).toMatchObject({
      theme,
      wave: 'off',
    })
    await playAt(at)
    expect($('current').textContent).toBe(`Chunk ${Math.floor(at)}`)
  }
  expect(fake.sent).toEqual([])
})

test('remembers its place while no app watches, and resumes there once', async () => {
  const start = (currentTime) => fake.interceptor({
    media: media(),
    currentTime,
  }).currentTime
  start(0)
  fake.time = 605
  fake.senders = ['phone']
  await vi.advanceTimersByTimeAsync(10_000)
  expect(start(20)).toBe(20)
  fake.senders = []
  await vi.advanceTimersByTimeAsync(10_000)
  expect(start(20)).toBe(605)
  expect(start(20)).toBe(20)
  // An app that rejoins knows the position from then on.
  await vi.advanceTimersByTimeAsync(10_000)
  fake.deliver(window_(0, 2))
  expect(start(20)).toBe(20)
})
