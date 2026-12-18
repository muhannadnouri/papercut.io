import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { createReadStream } from 'node:fs'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'
import { createServer } from 'vite'
import { remote } from 'webdriverio'

const args = process.argv.slice(2).map(path => resolve(path))
assert(args.length === 4, 'Usage: node check.mjs <corpus> <stage3> <native test binary> <output>')
const [corpus, stage3, binary, out] = args
const manifest = JSON.parse(await readFile(new URL('../fixtures/manifest.json', import.meta.url)))
const geometryBytes = await readFile(join(corpus, 'reference/geometry.json'))
assert.equal(createHash('sha256').update(geometryBytes).digest('hex'), manifest.references['reference/geometry.json'])
const geometry = JSON.parse(geometryBytes)
const cases = [
  {id: 'hybrid-cargo', phrase: 'Delivery reference FP 2048', pageIndex: 0, region: 'stamp-2'},
  {id: 'english-operations-scan', phrase: 'night crew', pageIndex: 1, region: 'continuation'},
  {id: 'rotated-scan', phrase: 'North Pier Operations', pageIndex: 0, region: 'title'},
  {id: 'arabic-mixed', phrase: 'Code AB-704', pageIndex: 0, region: 'latin-control'},
  {id: 'spanish-notice-scan', phrase: 'tres llaves', pageIndex: 0, region: 'opening', tesseract: true},
].map(row => ({...row, pdfHash: manifest.fixtures.find(fixture => fixture.id === row.id).sha256}))
const files = new Map()
for (const item of cases) {
  const pdf = join(corpus, 'pdf', item.id + '.pdf')
  assert.equal(createHash('sha256').update(await readFile(pdf)).digest('hex'), item.pdfHash)
  files.set('/fixtures/' + item.id + '.pdf', [pdf, 'application/pdf'])
  if (item.tesseract) continue
  const folder = join(stage3, 'myna-pdf', item.id)
  const pins = JSON.parse(await readFile(join(folder, 'manifest.json')))
  assert.equal(pins.source.sha256_before, item.pdfHash, item.id)
  assert.equal(pins.source.sha256_after, item.pdfHash, item.id)
  assert.equal(pins.runtime.native_requested, false)
  assert.equal(pins.myna_version, manifest.evaluation_runtime.myna)
  assert(pins.model.endsWith(manifest.evaluation_runtime.model_revision))
  assert.equal(pins.status, 'complete')
  for (const { index } of pins.pages) {
    files.set('/myna/' + item.id + '/' + index, [join(folder, 'page-' + String(index + 1).padStart(4, '0'), 'page.json'), 'application/json'])
  }
}

await mkdir(out, { recursive: true })
const profile = await mkdtemp(join(out, 'chromium-'))
const library = spawn(binary, ['replay_ocr_reader_library', '--ignored', '--nocapture'], {
  env: { ...process.env, PAPERCUT_OCR_CORPUS: corpus },
  stdio: ['pipe', 'pipe', 'inherit'],
})
const libraryClosed = once(library, 'close')
const lines = createInterface({input: library.stdout})
const pending = []
const libraryReady = new Promise((ready, reject) => {
  lines.on('line', line => {
    if (line === 'PAPERCUT_STAGE6_READY') ready()
    const prefix = 'PAPERCUT_STAGE6_RESULT '
    if (line.startsWith(prefix)) pending.shift()?.resolve(line.slice(prefix.length))
  })
  libraryClosed.then(([code]) => {
    const error = new Error('Native fixture exited ' + code)
    reject(error)
    for (const request of pending.splice(0)) request.reject(error)
  }, reject)
})
function requestLibrary(body) {
  return new Promise((resolve, reject) => {
    pending.push({resolve, reject})
    library.stdin.write(body + '\n', error => { if (error) reject(error) })
  })
}

const vite = await createServer({
  root: fileURLToPath(new URL('../../../', import.meta.url)),
  configFile: false, cacheDir: join(out, 'vite-cache'),
  server: { host: '127.0.0.1', port: 4191, strictPort: true, watch: null },
  plugins: [{
    name: 'local-ocr-panel',
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const file = files.get(request.url)
        try {
          if (file && request.method === 'GET') {
            response.setHeader('Content-Type', file[1])
            createReadStream(file[0]).pipe(response)
          } else if (request.method === 'POST' && request.url === '/library') {
            const chunks = []
            let size = 0
            for await (const chunk of request) {
              size += chunk.length
              if (size > 12 * 1024 ** 2) throw new Error('Acceptance IPC request exceeds the local cap')
              chunks.push(chunk)
            }
            const body = JSON.stringify(JSON.parse(Buffer.concat(chunks).toString()))
            response.setHeader('Content-Type', 'application/json')
            response.end(await requestLibrary(body))
          } else {
            next()
          }
        } catch (error) {
          response.statusCode = 500
          response.end(JSON.stringify({ Err: String(error) }))
        }
      })
    },
  }],
})

let driver, browser
try {
  await libraryReady
  await vite.listen()
  driver = spawn('chromedriver', ['--port=9527', '--allowed-ips=127.0.0.1'], {stdio: 'ignore'})
  for (let attempt = 0; attempt < 50; attempt++) {
    if ((await fetch('http://127.0.0.1:9527/status').catch(() => null))?.ok) break
    await delay(100)
  }
  browser = await remote({
    hostname: '127.0.0.1', port: 9527, path: '/', logLevel: 'error', connectionRetryCount: 0,
    capabilities: {
      browserName: 'chrome',
      'goog:chromeOptions': {binary: '/usr/bin/chromium', args: [
        '--headless=new', '--no-sandbox', '--disable-background-networking', '--disable-dev-shm-usage',
        '--disable-gpu', '--no-first-run', '--remote-debugging-pipe', '--user-data-dir=' + profile,
      ]},
    },
  })
  await browser.setTimeout({script: 120_000})
  await browser.setWindowSize(1100, 935)
  await browser.url('http://127.0.0.1:4191/experiments/myna-ocr/adapter/reader.html')
  await browser.waitUntil(() => browser.execute(() => Boolean(window.stage6)), {timeout: 15_000})
  const geometryResults = []
  for (const item of cases) {
    const result = await browser.execute(async fixture => {
      try {
        return await window.stage6(fixture)
      } catch (error) {
        return {error: error.stack ?? String(error)}
      }
    }, item)
    assert(!result.error, item.id + ': ' + result.error)
    const rotated = item.id === 'rotated-scan'
    const gold = geometry[rotated ? 'english-operations-scan' : item.id][item.pageIndex][item.region]
    let [left, top, right, bottom] = gold
    if (rotated) [left, top, right, bottom] = [result.layer.width - bottom, left, result.layer.width - top, right]
    const [x, y, width, height] = result.layer.blocks.find(block => block.order === result.selection.blockOrder).bounds
    const overlap = Math.max(0, Math.min(x + width, right) - Math.max(x, left))
      * Math.max(0, Math.min(y + height, bottom) - Math.max(y, top)) / (width * height)
    assert(overlap > 0.8, item.id + ' mapped outside its annotated region')
    geometryResults.push({id: item.id, page: item.pageIndex, region: item.region, areaOverlap: overlap})
    await writeFile(join(out, item.id + '.json'), JSON.stringify(result, null, 2) + '\n')
    await browser.saveScreenshot(join(out, item.id + '.png'))
    console.log(item.id + ' passed Find, Library search and TTS targeting')
  }
  await writeFile(join(out, 'geometry-check.json'), JSON.stringify(geometryResults, null, 2) + '\n')
  const audit = []
  for (const prompt of [
    {locale: 'en', theme: 'dark', width: 900, font: 16, searchable: false, action: 'Make Searchable'},
    {locale: 'fr', theme: 'light', width: 320, font: 32, searchable: true, action: 'Reconnaître le texte manquant'},
    {locale: 'ar', theme: 'dark', width: 320, font: 32, searchable: false, action: 'تفعيل البحث'},
  ]) {
    await browser.setWindowSize(prompt.width, 850)
    await browser.execute((row) => window.auditPrompt(row.locale, row.theme, row.font, row.searchable), prompt)
    await (await browser.$('.pdf-recognition-trigger')).click()
    const field = await browser.$('.pdf-recognition-prompt .app-select-button')
    await field.waitForDisplayed()
    await field.click()
    const options = await browser.$$('.app-select-popover [role="option"]')
    assert.equal(options.length, 2, prompt.locale)
    await browser.saveScreenshot(join(out, 'ocr-dropdown-' + prompt.locale + '.png'))
    if (prompt.locale === 'en') {
      await browser.keys(['ArrowDown'])
      await browser.keys(['Enter'])
    } else {
      await options[1].click()
    }
    await browser.waitUntil(() => browser.execute(() => document.querySelector('.pdf-recognition-prompt .app-select-button')
      ?.getAttribute('aria-expanded') === 'false'))
    const layout = await browser.execute(() => {
      const panel = document.querySelector('.pdf-recognition-prompt')
      const action = panel.querySelector('.pdf-recognition-prompt-primary')
      const select = panel.querySelector('.app-select-button')
      action.scrollIntoView({block: 'nearest'})
      const range = document.createRange()
      range.selectNodeContents(action.querySelector('span'))
      const label = range.getBoundingClientRect()
      const button = action.getBoundingClientRect()
      const border = getComputedStyle(select).borderTopColor
      return {
        viewport: innerWidth, direction: document.documentElement.dir, action: action.textContent.trim(),
        namedField: Boolean(document.getElementById(select.getAttribute('aria-labelledby'))?.textContent),
        visualIcon: Boolean(action.querySelector('svg[aria-hidden="true"]')),
        labelFits: label.left >= button.left - 1 && label.right <= button.right + 1 &&
          label.top >= button.top - 1 && label.bottom <= button.bottom + 1,
        noHorizontalScroll: panel.scrollWidth <= panel.clientWidth + 1,
        standardBorder: border !== 'rgba(0, 0, 0, 0)',
        selectFocus: document.activeElement === select,
      }
    })
    assert.equal(layout.viewport, prompt.width)
    assert.equal(layout.action, prompt.action)
    assert(layout.namedField && layout.visualIcon && layout.labelFits && layout.noHorizontalScroll &&
      layout.standardBorder && layout.selectFocus, JSON.stringify({prompt, layout}))
    await browser.saveScreenshot(join(out, 'ocr-prompt-' + prompt.locale + '.png'))
    await (await browser.$('.pdf-recognition-prompt-primary')).click()
    assert.equal(await browser.execute(() => document.getElementById('root').dataset.submittedLanguage), 'ara')
    audit.push({locale: prompt.locale, ...layout, submittedLanguage: 'ara'})
  }
  await browser.setWindowSize(900, 850)
  for (const review of [
    {state: 'failed', label: 'Retry Failed Pages', action: 'recognize'},
    {state: 'uncertain', label: 'Try a Different Layout', action: 'try-layout'},
  ]) {
    await browser.execute(state => window.auditPrompt('en', 'light', 16, true, state), review.state)
    await (await browser.$('.pdf-recognition-trigger')).click()
    const retry = await browser.$('.pdf-recognition-action-secondary')
    assert.equal(await retry.getText(), review.label)
    if (review.state === 'uncertain') {
      const accept = await browser.$('.pdf-recognition-action-primary')
      assert.equal(await accept.getText(), 'Use This Text')
      await browser.saveScreenshot(join(out, 'ocr-review-en.png'))
      await accept.click()
      assert.equal(await browser.execute(() => document.getElementById('root').dataset.submittedAction), 'accept')
    }
    await retry.click()
    assert.equal(await browser.execute(() => document.getElementById('root').dataset.submittedAction), review.action)
    audit.push(review)
  }
  await browser.execute(() => window.auditPrompt('en', 'light', 16, false, 'no-text'))
  const noText = await browser.$('.pdf-recognition-trigger')
  assert.match(await noText.getAttribute('aria-label'), /No text was recognized/)
  await noText.click()
  const retryLanguage = await browser.$('.pdf-recognition-prompt .app-select-button')
  assert(await retryLanguage.isEnabled())
  await retryLanguage.click()
  await (await browser.$$('.app-select-popover [role="option"]'))[1].click()
  await (await browser.$('.pdf-recognition-prompt-primary')).click()
  assert.equal(await browser.execute(() => document.getElementById('root').dataset.submittedLanguage), 'ara')
  audit.push({state: 'no-text', localizedStatus: true, submittedLanguage: 'ara'})
  await writeFile(join(out, 'ocr-ui-audit.json'), JSON.stringify(audit, null, 2) + '\n')
  console.log('Verified OCR copy, dropdown focus and submission in English, French and Arabic.')
  library.stdin.end()
  assert.equal((await libraryClosed)[0], 0)
} finally {
  await browser?.deleteSession()
  driver?.kill()
  library.stdin.end()
  await vite.close()
  await rm(profile, { recursive: true, force: true })
}
