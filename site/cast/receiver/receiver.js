// Papercut Cast receiver: plays the audiobook track the app LOADs and shows the
// chunk being read, with the previous and next chunks faded around it.
//
// Flow (protocol in docs/chromecast-casting.md, "Custom Namespace Protocol"):
// 1. The app LOADs the WAV; this page resets and waits for text.
// 2. The app sends `window` messages: up to ~30 chunks with their timing and text.
//    The first window after a LOAD fixes the session token; other sessions are
//    ignored from then on.
// 3. Every 50 ms the page maps the player's own currentTime to a chunk with the
//    app's findPlaybackChunk (timeline.js is generated from the app's source), so
//    text follows audio with no network delay.
// 4. When fewer than 5 chunks remain ahead, it asks for the next window (`from`);
//    when a seek leaves the window it asks by time (`atSec`), because only the app
//    holds the full timing table.
//
// Holding a section: once the book streams, the app sends `hold` with the URLs of
// compressed audio and text for up to 4 hours. The page downloads both while the
// stream plays on (a LOAD would silence it at once), then loads the copy in memory
// itself and needs the app no more. If that fails, the stream simply carries on.
//
// `media.customData` is `{id, offset, duration}`: the book, where the loaded audio
// starts in it, and the book's length (plus `hold`, the token of the `hold` message
// it came from). It also tells a returning app what is playing.
//
// Book text arrives only over the Cast channel (or that download) and lives only in memory. It is
// rendered with textContent, never as HTML.
import { findPlaybackChunk } from './timeline.js'

const NAMESPACE = 'urn:x-cast:io.papercut.reader'
const CAF = 'https://www.gstatic.com/cast/sdk/libs/caf_receiver/v3/cast_receiver_framework.js'
const KEEP_BEHIND = 30
const KEEP_AHEAD = 60
const LOW_WATER = 5
const RETRY_MS = 3000
const MAX_CHUNKS_PER_WINDOW = 200
const MAX_TEXT = 4000
// Seconds of slack when checking that a found chunk really holds `t`: players
// report slightly early or late positions around boundaries and seeks.
const SLACK = 0.05
// The trial device (Chromecast 3rd gen) played a 60 MB book and failed at 80 MB.
const MAX_BOOK_BYTES = 61_000_000
// shortcut: the few status strings are English only; pass the app locale in the
// LOAD customData if non-English users need them translated.

const element = (id) => document.getElementById(id)
const body = document.body

let session = null
let total = 0
let duration = 0
let byIndex = new Map()
let sorted = []
let shown = null
let request = null
let debug = false
let loads = 0
let bookUrl = null
/** The loaded media's `customData` (see above), or null. */
let info = null
/** The loaded audio and all its text are in memory: nothing to ask the app for. */
let held = false
/** A held section is taking over; the clock and the text do not match until it loads. */
let swapping = false

/** Appends a line to the on-screen log; only shown when the LOAD asked for debug. */
function log(message) {
  if (!debug) {
    return
  }
  const lines = (element('log').textContent + '\n' + message).split('\n').slice(-12)
  element('log').textContent = lines.join('\n')
}

/** Sets the visible state: idle, loading, playing, paused, ended or error. */
function setState(state, message = '') {
  body.dataset.state = state
  element('message').textContent = message
}

/** Forgets the previous LOAD's text; text for the new one comes next. */
function reset() {
  session = null
  total = 0
  duration = 0
  byIndex = new Map()
  sorted = []
  shown = null
  request = null
  held = false
}

/** Blanks the screen for a new book called `title`. */
function clear(title) {
  element('title').textContent = typeof title === 'string' ? title.slice(0, 200) : ''
  for (const id of ['previous', 'current', 'next']) {
    element(id).textContent = ''
  }
}

const isCount = (n, max) => Number.isInteger(n) && n >= 0 && n <= max
const isSeconds = (n) => Number.isFinite(n) && n >= 0

/**
 * Accepts only a well-formed v1 window, e.g.
 * `{v:1, type:'window', session:'…', total:412, from:120, chunks:[{i, startSec, durationSec, text}]}`.
 * Anything else, including a window from another session, is ignored.
 */
function isWindow(message, limit = MAX_CHUNKS_PER_WINDOW) {
  return message !== null
    && typeof message === 'object'
    && message.v === 1
    && message.type === 'window'
    && typeof message.session === 'string'
    && message.session.length > 0
    && message.session.length <= 64
    && (session === null || message.session === session)
    && isCount(message.total, 1_000_000)
    && (message.theme === undefined || message.theme === 'light' || message.theme === 'dark')
    && (message.wave === undefined || ['moving', 'still', 'off'].includes(message.wave))
    && Array.isArray(message.chunks)
    && message.chunks.length <= limit
    && message.chunks.every((chunk) => chunk !== null
      && typeof chunk === 'object'
      && isCount(chunk.i, message.total)
      && isSeconds(chunk.startSec)
      && isSeconds(chunk.durationSec)
      && typeof chunk.text === 'string')
}

/** Accepts only a well-formed v1 look, e.g. `{v:1, type:'look', theme:'dark', wave:'still'}`. */
function isLook(message) {
  return message?.v === 1
    && message.type === 'look'
    && ['light', 'dark'].includes(message.theme)
    && ['moving', 'still', 'off'].includes(message.wave)
}

/** Shows the app's theme and the background wave a message carries. */
function applyLook({ theme, wave }) {
  body.dataset.theme = theme ?? 'dark'
  body.dataset.wave = wave ?? 'still'
}

/** Applies the window's look, merges its chunks, then drops chunks far from what is playing (≈3 windows kept). */
function acceptWindow(message) {
  applyLook(message)
  session = message.session
  total = message.total
  for (const chunk of message.chunks) {
    byIndex.set(chunk.i, {
      i: chunk.i,
      startSec: chunk.startSec,
      durationSec: chunk.durationSec,
      text: chunk.text.slice(0, MAX_TEXT),
    })
  }
  const anchor = chunkAt(currentTime())?.i ?? message.chunks[0]?.i ?? 0
  for (const i of byIndex.keys()) {
    if (!held && (i < anchor - KEEP_BEHIND || i > anchor + KEEP_AHEAD)) {
      byIndex.delete(i)
    }
  }
  sorted = [...byIndex.values()].sort((a, b) => a.startSec - b.startSec)
  request = null
  // A window can bring the shown chunk's missing neighbour; show it now, not at the next chunk.
  if (shown) {
    showNeighbours(shown)
    fit(element('stage'), element('current'))
  }
  log(`window from=${message.chunks[0]?.i} n=${message.chunks.length} held=${byIndex.size}`)
}

/**
 * Downloads `url` into memory and returns its pieces, for a Blob. Reads the stream
 * piece by piece because `response.blob()` fails on the Chromecast at 17 MB.
 *
 * Example: `new Blob(await download('http://192.168.1.78:4102/…/book.ogg'))`.
 */
async function download(url) {
  const response = await fetch(url, { cache: 'no-store' })
  if (!response.ok) {
    throw new Error(`download ${response.status}`)
  }
  const reader = response.body.getReader()
  const parts = []
  let size = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) {
      return parts
    }
    size += value.length
    if (size > MAX_BOOK_BYTES) {
      await reader.cancel()
      throw new Error('book too big')
    }
    parts.push(value)
  }
}

/**
 * Accepts only a well-formed v1 `hold`, e.g. `{v:1, type:'hold', hold:'9f2c…',
 * id:'0987…', offset:300, length:14400, duration:24000, audio:'http://…/section.ogg', text:'http://…/section.json'}`.
 */
function isHold(message) {
  return message?.v === 1
    && message.type === 'hold'
    && ['hold', 'id'].every((key) => typeof message[key] === 'string' && message[key].length <= 64)
    && ['audio', 'text'].every((key) => /^http:/.test(message[key]))
    && isInfo(message)
    && isSeconds(message.length)
}

/** Whether `data` says which book is loaded and where in it: `{id, offset, duration}`. */
function isInfo(data) {
  return typeof data?.id === 'string' && data.id.length <= 64 && isSeconds(data.offset) && isSeconds(data.duration)
}

/**
 * Downloads a section, then swaps the playing stream for it at the moment playing.
 * Gives up quietly if a newer LOAD came or the listener left the section meanwhile;
 * throws if the download fails.
 *
 * Example: streaming at 605 s, section from 300 s → starts at 305 s in the section.
 */
async function hold(message, makeLoad) {
  const mine = loads
  const [audio, json] = await Promise.all([download(message.audio), download(message.text)])
  const text = {
    ...JSON.parse(await new Blob(json).text()),
    type: 'window',
    // The look may have changed since the section was made.
    theme: body.dataset.theme,
    wave: body.dataset.wave,
  }
  const at = (info?.offset ?? 0) + currentTime() - message.offset
  const state = player.getPlayerState()
  if (mine !== loads || info?.id !== message.id || state === 'IDLE' || !(at >= 0 && at < message.length)) {
    return
  }
  // The token of the text differs from the stream's.
  reset()
  if (!isWindow(text, 200_000)) {
    throw new Error('bad section')
  }
  const load = makeLoad()
  bookUrl = URL.createObjectURL(new Blob(audio, { type: 'audio/ogg' }))
  info = {
    id: message.id,
    offset: message.offset,
    duration: message.duration,
    hold: message.hold,
  }
  load.media = {
    ...player.getMediaInformation(),
    contentId: bookUrl,
    contentUrl: bookUrl,
    contentType: 'audio/ogg',
    customData: info,
  }
  load.currentTime = at
  load.autoplay = state !== 'PAUSED'
  load.playbackRate = player.getPlaybackRate()
  held = true
  swapping = true
  acceptWindow(text)
  log('holding a section')
  await player.load(load)
}

const PLACE = 'papercut:place'

/**
 * Remembers where the book is while no app is watching, so the next cast resumes
 * there even if the TV closed this page (20 minutes paused) in between.
 * Example: phone off, 1:10:05 into the book → `{id, at: 4205}` in localStorage.
 */
function savePlace(context) {
  const t = currentTime()
  if (info && t >= 0 && context.getSenders().length === 0) {
    localStorage.setItem(PLACE, JSON.stringify({
      id: info.id,
      at: info.offset + t,
    }))
  }
}

/**
 * Where to start `load`: its own position, or the remembered one when that is
 * further on in the same book. The remembered place is used once.
 * shortcut: "further on" wins even if the listener went back on purpose in the app
 * since; send the app's last-listened time if that annoys anyone.
 */
function takePlace(load) {
  let place = null
  try {
    place = JSON.parse(localStorage.getItem(PLACE))
  } catch {
    // Unreadable: same as none.
  }
  localStorage.removeItem(PLACE)
  const start = load.currentTime ?? 0
  const at = place?.id === info?.id ? place?.at - (info?.offset ?? 0) : NaN
  return at > start && at < info.duration ? at : start
}

let player = null
const currentTime = () => player?.getCurrentTimeSec() ?? NaN

/**
 * The loaded chunk that holds time `t`, or null. findPlaybackChunk assumes a
 * complete table and clamps; the held window is partial, so confirm the hit.
 */
function chunkAt(t) {
  if (!(t >= 0) || sorted.length === 0) {
    return null
  }
  const chunk = findPlaybackChunk({
    audioDurationSec: duration,
    chunks: sorted,
  }, t)
  if (!chunk) {
    return null
  }
  const inside = t >= chunk.startSec - SLACK && t < chunk.startSec + chunk.durationSec + SLACK
  return inside ? chunk : null
}

/**
 * Asks the app for text, once per distinct request, retrying after RETRY_MS in
 * case a message was lost. All `atSec` requests share one key so a moving clock
 * does not send one per tick.
 */
function ask(context, need) {
  const key = need.from === undefined ? 'at' : `from:${need.from}`
  const now = Date.now()
  if (request && request.key === key && now - request.at < RETRY_MS) {
    return
  }
  request = {
    key,
    at: now,
  }
  context.sendCustomMessage(NAMESPACE, undefined, {
    v: 1,
    type: 'need',
    session,
    ...need,
  })
  log(`need ${key}`)
}

/**
 * Shows `chunk` between its neighbours at once, fading the lines in over 300 ms.
 * Swapping first and fading after keeps the text in step with the audio; a
 * fade-out-then-swap would add its whole duration as lag.
 */
function render(chunk) {
  shown = chunk
  const stage = element('stage')
  showNeighbours(chunk)
  element('current').textContent = chunk.text
  fit(stage, element('current'))
  stage.classList.remove('changing')
  // Reading layout restarts the CSS animation when the class is added again.
  void stage.offsetWidth
  stage.classList.add('changing')
}

/**
 * Fills the dimmed previous/next lines around `chunk` from the held window,
 * without the fade. Used by render and when a new window arrives.
 * Example: chunk 29 shown with only 0–29 held → next is empty until the window
 * from 30 lands, then this fills it.
 */
function showNeighbours(chunk) {
  element('previous').textContent = byIndex.get(chunk.i - 1)?.text ?? ''
  element('next').textContent = byIndex.get(chunk.i + 1)?.text ?? ''
}

const FONT_MAX_VH = 6.4
// ≈26 px at 720p, 39 px at 1080p: still readable from the couch.
const FONT_MIN_VH = 3.6

/**
 * Show the whole current chunk: never cut it with an ellipsis.
 *
 * Flow: start the current line at full size and step it down 0.4vh until the
 * stage stops overflowing. If it still overflows at the floor, hide the faded
 * previous/next lines (context matters less than the line being read) and
 * fit again. Runs once per chunk change, at most ~14 layouts.
 *
 * Example: a 900-character chunk on 1080p ends near 4vh with side lines shown;
 * a short sentence stays at 6.4vh.
 */
function fit(stage, current) {
  stage.classList.remove('crowded')
  for (const crowded of [false, true]) {
    stage.classList.toggle('crowded', crowded)
    // Whole steps: summing 0.4s drifts below FONT_MIN_VH and skips the floor size.
    for (let step = 0; step <= Math.round((FONT_MAX_VH - FONT_MIN_VH) / 0.4); step += 1) {
      current.style.fontSize = `${(FONT_MAX_VH - step * 0.4).toFixed(1)}vh`
      if (stage.scrollHeight <= stage.clientHeight) {
        return
      }
    }
  }
}

/** One 50 ms step: follow the audio and keep the window topped up. */
function tick(context) {
  if (session === null || swapping) {
    return
  }
  const t = currentTime()
  if (!(t >= 0)) {
    return
  }
  const chunk = chunkAt(t)
  if (!chunk) {
    if (!held) {
      ask(context, { atSec: t })
    }
    return
  }
  if (chunk.i !== shown?.i) {
    render(chunk)
  }
  let last = chunk.i
  while (byIndex.has(last + 1)) {
    last += 1
  }
  if (!held && last - chunk.i < LOW_WATER && last + 1 < total) {
    ask(context, { from: last + 1 })
  }
}

/** Loads Google's receiver library, which every Cast receiver must use. */
function loadFramework() {
  return new Promise((resolve, reject) => {
    const script = document.createElement('script')
    script.src = CAF
    script.onload = resolve
    script.onerror = reject
    document.head.append(script)
  })
}

async function start() {
  await loadFramework()
  const { framework } = window.cast
  const context = framework.CastReceiverContext.getInstance()
  player = context.getPlayerManager()
  const events = framework.events.EventType

  player.setMessageInterceptor(framework.messages.MessageType.LOAD, (load) => {
    // Our own swap to a held section.
    if (load.media?.contentUrl === bookUrl && bookUrl) {
      return load
    }
    loads += 1
    debug = load.customData?.debug === true
    element('log').hidden = !debug
    reset()
    swapping = false
    clear(load.media?.metadata?.title)
    URL.revokeObjectURL(bookUrl)
    bookUrl = null
    info = isInfo(load.media?.customData) ? load.media.customData : null
    load.currentTime = takePlace(load)
    setState('loading')
    return load
  })
  player.addEventListener(events.PLAYER_LOAD_COMPLETE, () => {
    swapping = false
    duration = player.getDurationSec()
    log(`loaded duration=${duration.toFixed(1)}`)
  })
  player.addEventListener(events.PLAYING, () => setState('playing'))
  player.addEventListener(events.PAUSE, () => setState('paused'))
  player.addEventListener(events.ENDED, () => {
    // The section's end is not the book's: the app sends the next one.
    const more = held && info.offset + duration < info.duration - 1
    if (!more) {
      info = null
      localStorage.removeItem(PLACE)
    }
    setState(more ? 'paused' : 'ended', more ? 'Open Papercut to continue' : 'The end')
  })
  player.addEventListener(events.BUFFERING, (event) => {
    body.dataset.buffering = String(event.isBuffering)
  })
  player.addEventListener(events.ERROR, (event) => {
    setState('error', 'This audiobook could not be played.')
    log(`player error ${event.detailedErrorCode ?? ''}`)
  })

  context.addCustomMessageListener(NAMESPACE, (event) => {
    // Papercut is back, so it knows the position. (Other apps may connect too.)
    localStorage.removeItem(PLACE)
    if (isWindow(event.data)) {
      acceptWindow(event.data)
    } else if (isLook(event.data)) {
      applyLook(event.data)
    } else if (isHold(event.data)) {
      hold(event.data, () => new framework.messages.LoadRequestData()).catch((error) => log(`hold failed: ${error}`))
    } else {
      log('ignored message')
    }
  })

  const options = new framework.CastReceiverOptions()
  options.customNamespaces = { [NAMESPACE]: framework.system.MessageType.JSON }
  context.start(options)
  setInterval(() => tick(context), 50)
  setInterval(() => savePlace(context), 10_000)
}

// Cast devices identify as CrKey; anywhere else this is just a page in a browser.
if (/CrKey/.test(navigator.userAgent)) {
  start().catch(() => setState('error', 'The Cast receiver could not start.'))
} else {
  setState('browser')
}
