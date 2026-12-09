// @vitest-environment node
// The Cast receiver shrinks long chunks to fit the TV instead of cutting them off.
// jsdom has no layout, so this runs the real page, CSS and fit() in Chromium.
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import {
  join,
  resolve,
} from 'node:path'
import { pathToFileURL } from 'node:url'
import {
  afterAll,
  beforeAll,
  describe,
  expect,
  it,
} from 'vitest'
import {
  browser,
  runBrowserFixture,
} from '../../src/tts/playAnywhere/browserCaptureFixture'

const receiver = resolve('site/cast/receiver')
const url = (path: string) => pathToFileURL(path).href
let directory: string

beforeAll(() => {
  directory = mkdtempSync(join(tmpdir(), 'papercut-receiver-fit-'))
})

afterAll(() => {
  rmSync(directory, {
    recursive: true,
    force: true,
  })
})

/**
 * Writes the receiver page with its own script swapped for a driver that fakes the
 * Cast framework, plays chunks from short to past what fits, and posts what each
 * looked like: font size (vh), whether the side lines were hidden, overflow (px).
 */
function frame(): string {
  const driver = `<script type="module">
    import { installFakeCast } from ${JSON.stringify(url(resolve('site/source/fakeCastReceiver.mjs')))}
    const fake = installFakeCast(window)
    await import(${JSON.stringify(url(join(receiver, 'receiver.js')))})
    await new Promise(done => setTimeout(done))
    fake.load('Book', 100)
    const sentence = 'The quick brown fox jumps over the lazy dog. '
    const sizes = [40, 500, 900, 2400]
    const texts = sizes.map(n => sentence.repeat(Math.ceil(n / sentence.length)).slice(0, n))
    // One unbroken 200-character token, e.g. an identifier or URL.
    texts.push('x'.repeat(200))
    const keys = [...sizes, 'token']
    fake.deliver({ v: 1, type: 'window', session: 's', total: texts.length, from: 0,
      chunks: texts.map((text, i) => ({ i, startSec: i * 10, durationSec: 10, text })) })
    const result = {}
    for (const [i, n] of keys.entries()) {
      fake.time = i * 10 + 5
      await new Promise(done => setTimeout(done, 200))
      const stage = document.getElementById('stage')
      const current = document.getElementById('current')
      result[n] = { vh: parseFloat(current.style.fontSize), crowded: stage.classList.contains('crowded'),
        overflow: stage.scrollHeight - stage.clientHeight, length: current.textContent.length,
        wide: current.scrollWidth - current.clientWidth }
    }
    parent.postMessage({ type: 'capture-result', result }, '*')
  </script>`
  const html = readFileSync(join(receiver, 'index.html'), 'utf8')
    .replace('href="receiver.css"', `href="${url(join(receiver, 'receiver.css'))}"`)
    .replace('<script type="module" src="receiver.js"></script>', driver)
  const path = join(directory, 'receiver.html')
  writeFileSync(path, html)
  return path
}

describe.skipIf(!browser)('Cast receiver text fit in Chromium', () => {
  it('keeps short chunks large, shrinks long ones, drops side lines last and stops at the floor size', async () => {
    const result = await runBrowserFixture(directory, frame(), 1280)
    // The fixture viewport is 1280x600, a little shorter than a 720p TV.
    expect(result[40]).toEqual({
      vh: 6.4,
      crowded: false,
      overflow: 0,
      length: 40,
      wide: 0,
    })
    expect(result[500]).toMatchObject({
      crowded: false,
      overflow: 0,
      length: 500,
    })
    expect(result[500].vh).toBeLessThan(6.4)
    expect(result[900]).toMatchObject({
      crowded: true,
      overflow: 0,
      length: 900,
    })
    // Past what fits: the floor size, side lines hidden, text never cut.
    expect(result[2400]).toMatchObject({
      vh: 3.6,
      crowded: true,
      length: 2400,
    })
    // A long unbroken token wraps instead of running off the side of the TV.
    expect(result.token).toMatchObject({
      overflow: 0,
      length: 200,
      wide: 0,
    })
  }, 20_000)
})
