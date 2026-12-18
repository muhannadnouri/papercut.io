import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'
import { createServer } from 'vite'
import { remote } from 'webdriverio'

assert(process.argv[2], 'Usage: node check_review.mjs <translation panel>')
const out = resolve(process.argv[2])
const panel = JSON.parse(await readFile(join(out, 'inputs.json')))
const profile = await mkdtemp(join(out, 'browser-'))
const base = 'http://127.0.0.1:4190'
const page = base + '/experiments/myna-ocr/translation/check_review.html'
const vite = await createServer({
  root: fileURLToPath(new URL('../../../', import.meta.url)), configFile: false,
  cacheDir: join(out, 'vite-cache'),
  server: { host: '127.0.0.1', port: 4190, strictPort: true, watch: null },
  plugins: [{
    name: 'frozen-translation-review',
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const match = /^\/review\/(fr|es)\/myna\/(reopened\.html|source\.html|receipt\.json)$/.exec(request.url)
        if (request.method !== 'GET' || !match) return next()
        response.setHeader('Content-Type', match[2].endsWith('.json') ? 'application/json' : 'text/html; charset=utf-8')
        try {
          response.end(await readFile(join(out, match[1], 'myna', match[2])))
        } catch {
          response.statusCode = 404
          response.end()
        }
      })
    },
  }],
})

let driver, browser
try {
  await vite.listen()
  driver = spawn('chromedriver', ['--port=9526', '--allowed-ips=127.0.0.1'], { stdio: 'ignore' })
  for (let attempt = 0; attempt < 50; attempt++) {
    if ((await fetch('http://127.0.0.1:9526/status').catch(() => null))?.ok) break
    await delay(100)
  }
  browser = await remote({
    hostname: '127.0.0.1', port: 9526, path: '/', logLevel: 'error', connectionRetryCount: 0,
    capabilities: {
      browserName: 'chrome',
      'goog:chromeOptions': { binary: '/usr/bin/chromium', args: [
        '--headless=new', '--no-sandbox', '--disable-background-networking', '--disable-dev-shm-usage',
        '--disable-gpu', '--no-first-run', '--remote-debugging-pipe', '--user-data-dir=' + profile,
      ] },
    },
  })
  const ocr = []
  await browser.setWindowSize(320, 820)
  for (const language of ['fr', 'ar']) {
    await browser.url(page + '?ocr=' + language)
    await (await browser.$('.pdf-recognition-trigger')).click()
    await (await browser.$('.pdf-recognition-prompt-primary')).waitForDisplayed()
    const layout = await browser.execute(() => {
      const panel = document.querySelector('.pdf-recognition-prompt')
      const action = panel.querySelector('.pdf-recognition-prompt-primary')
      action.scrollIntoView({ block: 'nearest' })
      const box = panel.getBoundingClientRect()
      const button = action.getBoundingClientRect()
      const range = document.createRange()
      range.selectNodeContents(action)
      const label = range.getBoundingClientRect()
      return {
        viewport: innerWidth, direction: document.documentElement.dir,
        withinPanel: button.left >= box.left - 1 && button.right <= box.right + 1,
        labelFits: label.left >= button.left - 1 && label.right <= button.right + 1
          && label.top >= button.top - 1 && label.bottom <= button.bottom + 1,
        noHorizontalScroll: panel.scrollWidth <= panel.clientWidth + 1,
      }
    })
    await browser.saveScreenshot(join(out, 'ocr-prompt-' + language + '.png'))
    ocr.push({ language, ...layout })
  }
  await writeFile(join(out, 'ocr-layout.json'), JSON.stringify(ocr, null, 2) + '\n')
  for (const row of ocr) {
    assert.equal(row.viewport, 320)
    assert(row.withinPanel && row.labelFits && row.noHorizontalScroll, JSON.stringify(row))
  }

  await browser.setWindowSize(520, 900)
  for (const language of ['es', 'fr']) {
    await browser.url(page + '?language=' + language)
    const passage = await browser.$('.document-html-content #p1-b1')
    try {
      await passage.waitForDisplayed({ timeout: 10_000 })
    } catch (error) {
      const detail = await browser.execute(() => document.body.dataset.fixtureError || document.body.innerText.slice(0, 250))
      throw new Error(language + ' reader failed to render: ' + detail, { cause: error })
    }
    await passage.click()
    await (await browser.$('.reader-floating-actions .reader-comparison-btn')).click()
    await browser.waitUntil(() => browser.execute(() => document.activeElement?.id === 'p1-b1'
      && ['es', 'fr'].includes(document.querySelector('.document-html-surface').lang)),
    { timeoutMsg: 'View Original did not focus the corresponding reconstructed passage' })
    await browser.saveScreenshot(join(out, language, 'source-comparison.png'))
    await (await browser.$('#reading-page-1 a[href="#source-page-1"]')).click()
    await browser.waitUntil(() => browser.execute(() => {
      const page = document.querySelector('#source-page-1')
      const rect = page.getBoundingClientRect()
      return !location.hash && rect.top >= 0 && rect.top < innerHeight - 50
        && page.querySelector('img').naturalWidth > 0
    }), { timeoutMsg: 'Source preview was not visible' })
    await browser.saveScreenshot(join(out, language, 'source-page.png'))
    await (await browser.$('.reader-floating-actions .reader-comparison-btn')).click()
    await browser.waitUntil(() => browser.execute(() => document.querySelector('.document-html-surface').lang === 'en'))
  }
  for (const { language, arm } of panel) {
    const folder = join(out, language, arm)
    await browser.url(pathToFileURL(join(folder, 'english.html')).href)
    assert(await browser.execute(() => document.documentElement.lang === 'en'
      && [...document.images].every(image => image.complete && image.naturalWidth > 0)))
    await (await browser.$('.translation-note a')).click()
    assert.equal(await browser.getUrl(), pathToFileURL(join(folder, 'original.html')).href)
  }
  await writeFile(join(out, 'browser-check.json'), JSON.stringify({
    browser: await browser.execute(() => navigator.userAgent),
    viewOriginalAndReturn: ['es/myna', 'fr/myna'], offlinePairedExports: panel.length,
    ocrLayout: ocr,
  }, null, 2) + '\n')
  console.log('Verified both reader comparison paths, six local exports and the narrow OCR prompts.')
} finally {
  await browser?.deleteSession()
  driver?.kill()
  await vite.close()
  await rm(profile, { recursive: true, force: true })
}
