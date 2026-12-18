import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'
import { createServer } from 'vite'
import { remote } from 'webdriverio'

const root = fileURLToPath(new URL('../../../', import.meta.url))
assert(process.argv[2], 'Usage: node check_reader.mjs <review directory>')
const out = resolve(process.argv[2])
const cases = Object.keys(JSON.parse(await readFile(new URL('./examples.json', import.meta.url))))
const profile = await mkdtemp(join(out, 'chromium-'))
const vite = await createServer({
  root, configFile: false, cacheDir: join(out, 'vite-cache'),
  server: { host: '127.0.0.1', port: 4189, strictPort: true, watch: null },
  plugins: [{
    name: 'reading-copy-examples',
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const parts = /^\/examples\/([a-z-]+)\/(papercut\.html|import-check\.json)$/.exec(request.url)
        if (request.method !== 'GET' || !parts || !cases.includes(parts[1])) return next()
        try {
          const file = parts[2]
          const mime = file.endsWith('.json') ? 'application/json' : 'text/html; charset=utf-8'
          response.setHeader('Content-Type', mime)
          response.end(await readFile(join(out, parts[1], file)))
        } catch (error) {
          response.statusCode = 500
          response.end(String(error))
        }
      })
    },
  }],
})

const origin = 'http://127.0.0.1:4189'
let driver, browser
try {
  await vite.listen()
  driver = spawn('chromedriver', ['--port=9525', '--allowed-ips=127.0.0.1'], { stdio: 'ignore' })
  for (let attempt = 0; attempt < 50; attempt++) {
    const response = await fetch('http://127.0.0.1:9525/status').catch(() => null)
    if (response?.ok) break
    await delay(100)
  }
  browser = await remote({
    hostname: '127.0.0.1', port: 9525, path: '/', logLevel: 'error',
    connectionRetryTimeout: 30_000, connectionRetryCount: 0,
    capabilities: {
      browserName: 'chrome',
      'goog:chromeOptions': { binary: '/usr/bin/chromium', args: [
        '--headless=new', '--no-sandbox', '--disable-background-networking', '--disable-dev-shm-usage',
        '--disable-gpu', '--no-first-run', '--remote-debugging-pipe', '--user-data-dir=' + profile,
      ] },
    },
  })
  async function follow(selector, target) {
    const before = await browser.execute(() => Number(document.getElementById('root').dataset.browseCount))
    await (await browser.$(selector)).click()
    await browser.waitUntil(() => browser.execute((id, count) => {
      const rect = document.getElementById(id).getBoundingClientRect()
      return !location.hash && rect.top >= 0 && rect.top < innerHeight - 100
        && Number(document.getElementById('root').dataset.browseCount) > count
    }, target, before), { timeout: 6000, timeoutMsg: 'Reader failed to reach ' + target })
  }
  for (const name of cases) {
    const directory = join(out, name)
    const provenance = JSON.parse(await readFile(join(directory, 'provenance.json')))
    const receipt = JSON.parse(await readFile(join(directory, 'import-check.json')))
    const sanitized = await readFile(join(directory, 'papercut.html'), 'utf8')
    const frameStyle = '<style>img{max-width:100%;height:auto}table{max-width:100%;border-collapse:collapse}'
      + 'td,th{border:1px solid #888;padding:.2em;overflow-wrap:anywhere}figure{margin-inline:0}</style>'
    await writeFile(join(directory, 'comparison-copy.html'), sanitized.replace('</head>', frameStyle + '</head>'))
    await browser.setWindowSize(1460, 950)
    await browser.url(pathToFileURL(join(directory, 'review.html')).href)
    await browser.waitUntil(() => browser.execute(() => document.readyState === 'complete'
      && document.querySelectorAll('iframe').length === 3
      && [...document.images].every(image => image.complete && image.naturalWidth > 0)))
    for (const index of [0, 1, 2]) {
      await browser.switchToFrame(index)
      assert(await browser.execute(() => document.body.textContent.trim().length > 0
        && [...document.images].every(image => image.complete && image.naturalWidth > 0)))
      await browser.switchToParentFrame()
    }
    await browser.saveScreenshot(join(directory, 'comparison.png'))

    await browser.setWindowSize(420, 850)
    await browser.url(origin + '/experiments/myna-ocr/reading-copy/check_reader.html?case=' + name)
    await browser.waitUntil(() => browser.execute((images) => {
      const article = document.querySelector('article.document-html-surface')
      const rasterImages = article && [...article.querySelectorAll('img')]
      return rasterImages?.length === images && rasterImages.every(image => image.complete && image.naturalWidth > 0)
    }, receipt.images), { timeout: 15000 })
    const layout = await browser.execute(() => {
      const article = document.querySelector('article.document-html-surface')
      return {
        lang: article.lang,
        dir: article.dir,
        autoBlocks: article.querySelectorAll('[dir="auto"]').length,
        imageOverflow: [...article.querySelectorAll('img')].some(image =>
          image.getBoundingClientRect().width > article.getBoundingClientRect().width),
        pageOverflow: document.documentElement.scrollWidth > innerWidth,
        content: article.textContent,
        table: article.querySelector('table')?.textContent ?? '',
        figure: Boolean(article.querySelector('figure img + figcaption')),
        joins: article.querySelectorAll('#p1-b7 + nav a[href^="#source-page-"]').length,
      }
    })
    assert.equal(layout.pageOverflow, false, name)
    assert.equal(layout.imageOverflow, false, name)
    if (name === 'arabic-mixed') {
      assert.equal(layout.lang, 'ar')
      assert.equal(layout.dir, 'rtl')
      assert(layout.autoBlocks > 0)
    }
    if (name === 'english-operations-scan') {
      assert.equal(layout.joins, 2)
      assert(layout.figure)
      assert.equal(layout.content.match(/before handing over the ledger to the night crew\./g)?.length, 1)
    }
    if (name === 'french-notice-scan') {
      assert.match(layout.table, /08:95/)
      assert.match(layout.content, /The source shows 08:05/)
    }
    if (name === 'partial') assert.match(layout.content, /Source page 2 was not processed/)
    await browser.saveScreenshot(join(directory, 'reader.png'))
    const page = provenance.source.pages
    await follow('#reading-page-' + page + ' a[href="#source-page-' + page + '"]', 'source-page-' + page)
    await browser.saveScreenshot(join(directory, 'reader-source.png'))
    await follow('#source-page-' + page + ' a[href="#reading-page-' + page + '"]', 'reading-page-' + page)
    await writeFile(join(directory, 'browser-check.json'), JSON.stringify({
      browser: await browser.execute(() => navigator.userAgent), images: receipt.images,
      lang: layout.lang, dir: layout.dir, responsive_images: true,
      source_and_return_navigation: true, app_hash_unchanged: true, file_url_comparison: true,
    }, null, 2) + '\n')
    console.log(name + ' passed reader layout and source navigation')
  }
} finally {
  await browser?.deleteSession()
  driver?.kill()
  await vite.close()
  await rm(profile, { recursive: true, force: true })
}
