import assert from 'node:assert/strict'
import {execFileSync, spawn} from 'node:child_process'
import {createHash} from 'node:crypto'
import {createReadStream, readFileSync} from 'node:fs'
import {mkdir, readFile, writeFile} from 'node:fs/promises'
import {join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {setTimeout as delay} from 'node:timers/promises'
import {createServer} from 'vite'
import {remote} from 'webdriverio'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const manifest = JSON.parse(await readFile(new URL('../fixtures/manifest.json', import.meta.url), 'utf8'))
const [, , corpus, output, selection] = process.argv
assert(corpus && output, 'usage: node browser.mjs <corpus directory> <output directory> [--retry, --pdf-parity or fixture ID]')
const out = resolve(output)
const retry = selection === '--retry'
const parity = selection === '--pdf-parity'
const fixtures = manifest.fixtures.filter((fixture) => !selection || retry || parity || fixture.id === selection)
assert(fixtures.length)
const withoutSharedRaster = new Set([
  'blank', 'malformed', 'encrypted', 'native-unicode', 'corrupt-tounicode', 'misleading-text',
])
const matched = fixtures.filter((fixture) => parity
  ? !['malformed', 'encrypted'].includes(fixture.id)
  : !withoutSharedRaster.has(fixture.id))
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex')
const paths = new Map(fixtures.map((spec) => ['/corpus/' + spec.id + '.pdf', join(corpus, spec.path)]))

async function verifySources() {
  for (const fixture of fixtures) {
    assert.equal(sha256(await readFile(join(corpus, fixture.path))), fixture.sha256, fixture.id)
  }
}

const checkedAssets = new Map([
  ['tesseract/worker.min.js', 'tesseract.js/dist/worker.min.js'],
  ['tesseract/lang/eng.traineddata.gz', '@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz'],
  ['tesseract/lang/ara.traineddata.gz', '@tesseract.js-data/ara/4.0.0_best_int/ara.traineddata.gz'],
])
for (const kind of ['lstm', 'simd-lstm', 'relaxedsimd-lstm']) {
  for (const ext of ['wasm', 'wasm.js']) {
    const name = 'tesseract-core-' + kind + '.' + ext
    checkedAssets.set('tesseract/core/' + name, 'tesseract.js-core/' + name)
  }
}

const runtimeAssets = {}
for (const [asset, packagePath] of checkedAssets) {
  const hash = sha256(await readFile(join(root, 'public', asset)))
  assert.equal(hash, sha256(await readFile(join(root, 'node_modules', packagePath))), 'Run npm run prepare:pdf-assets with default assets')
  runtimeAssets[asset] = hash
}
await verifySources()
await mkdir(join(out, 'rasters'), {recursive: true})
const requests = new Set()
const rasterFiles = new Set(matched.flatMap((spec) => spec.pages.map((index) => '/rasters/' + spec.id + '-' + index + '.png')))

const vite = await createServer({
  root, configFile: false, cacheDir: join(out, 'vite-cache'), clearScreen: false,
  server: {host: '127.0.0.1', port: 4174, strictPort: true, watch: null},
  plugins: [{
    name: 'frozen-corpus',
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const url = request.url?.split('?')[0]
        if (url?.startsWith('/tesseract/') || url?.startsWith('/pdfjs/')) requests.add(url)
        const file = paths.get(url)
        try {
          if (file && request.method === 'GET') {
            response.setHeader('Content-Type', 'application/pdf')
            createReadStream(file).pipe(response)
          } else if (retry && rasterFiles.has(url) && request.method === 'GET') {
            response.setHeader('Content-Type', 'image/png')
            response.end(await readFile(join(out, url.slice(1))))
          } else if (rasterFiles.has(url) && request.method === 'POST') {
            const chunks = []
            let size = 0
            for await (const chunk of request) {
              size += chunk.length
              if (size > 36_000_000) throw new Error('Raster upload exceeded 36 MB')
              chunks.push(chunk)
            }
            await writeFile(join(out, url.slice(1)), Buffer.concat(chunks), {flag: 'wx'})
            response.statusCode = 201
            response.end()
          } else {
            next()
          }
        } catch (error) {
          response.statusCode = 500
          response.end(String(error))
        }
      })
    },
  }],
})
await vite.listen()
const driver = spawn('chromedriver', ['--port=9515', '--allowed-ips=127.0.0.1'], {stdio: 'ignore'})

function browserMemory(pid) {
  const children = new Map()
  const lines = execFileSync('ps', ['-e', '-o', 'pid=,ppid=,rss='], {encoding: 'utf8'})
  for (const line of lines.trim().split('\n')) {
    const [child, parent, rss] = line.trim().split(/\s+/).map(Number)
    if (!children.has(parent)) children.set(parent, [])
    children.get(parent).push({pid: child, rss})
  }
  const descendants = (parent) => (children.get(parent) ?? []).flatMap((child) => [child, ...descendants(child.pid)])
  const processes = descendants(pid)
  let pss = 0
  let read = 0
  for (const child of processes) {
    try {
      const match = /^Pss:\s+(\d+) kB$/m.exec(readFileSync('/proc/' + child.pid + '/smaps_rollup', 'utf8'))
      if (match) {
        pss += Number(match[1])
        read++
      }
    } catch {
      // A process may exit between ps and its memory read.
    }
  }
  return {
    pss: read && read === processes.length ? pss : 0,
    rss: processes.reduce((sum, child) => sum + child.rss, 0),
  }
}

async function measure(mode, operation) {
  let peakPssKiB = 0
  let peakRssSumKiB = 0
  const timer = setInterval(() => {
    const memory = browserMemory(driver.pid)
    peakPssKiB = Math.max(peakPssKiB, memory.pss)
    peakRssSumKiB = Math.max(peakRssSumKiB, memory.rss)
  }, 250)
  let browser
  try {
    browser = await remote({
      hostname: '127.0.0.1', port: 9515, path: '/', logLevel: 'error',
      connectionRetryTimeout: 240_000, connectionRetryCount: 0,
      capabilities: {
        browserName: 'chrome',
        'goog:chromeOptions': {binary: '/usr/bin/chromium', args: [
          '--headless=new', '--no-sandbox', '--disable-background-networking',
          '--disable-dev-shm-usage', '--disable-gpu', '--no-default-browser-check',
          '--no-first-run', '--remote-debugging-pipe',
        ]},
      },
    })
    await browser.setTimeout({script: 220_000})
    await browser.url('http://127.0.0.1:4174/experiments/myna-ocr/benchmark/browser.html')
    await browser.waitUntil(() => browser.execute(() => Boolean(window.benchmark)), {timeout: 15_000})
    const version = await browser.execute(() => navigator.userAgent)
    const started = performance.now()
    const result = await operation(browser)
    const seconds = (performance.now() - started) / 1000
    await writeFile(join(out, 'browser-' + mode + '.json'), JSON.stringify({
      ...result, seconds, peakPssKiB: peakPssKiB || null, peakRssSumKiB: peakRssSumKiB || null,
      browser: version, asset_requests: [...requests].sort(), runtimeAssets,
    }, null, 2) + '\n')
  } finally {
    clearInterval(timer)
    await browser?.deleteSession()
  }
}

try {
  for (let attempt = 0; attempt < 50; attempt++) {
    try {
      const response = await fetch('http://127.0.0.1:9515/status')
      if (response.ok) break
    } catch {
      await delay(100)
    }
  }
  if (retry) {
    const selected = new Set(['arabic-book', 'arabic-book-degraded', 'arabic-mixed', 'arabic-source-ocr', 'rotated-scan'])
    const raw = JSON.parse(await readFile(join(out, 'browser-rasters.json'), 'utf8'))
    const receipts = raw.pages.filter((row) => selected.has(row.id))
    for (const row of receipts) {
      assert.equal(sha256(await readFile(join(out, row.raster))), row.raster_sha256)
    }
    await measure('retry', (browser) => browser.execute(
      async (rows) => window.benchmark.retryRasters(rows), receipts,
    ))
  } else {
    await measure('pdf', async (browser) => {
      const documents = []
      for (const fixture of fixtures) {
        const document = await browser.execute(async (spec) => window.benchmark.papercutPdf(spec), fixture)
        documents.push(document)
        console.log(fixture.id, document.importStatus ?? document.importFailures, document.finalStatus, document.recognitionError ?? '')
      }
      return {documents}
    })
    if (matched.length) {
      await measure('rasters', async (browser) => {
        const result = await browser.execute(async (specs) => window.benchmark.sharedRasters(specs), matched)
        for (const page of result.pages) {
          assert.equal(sha256(await readFile(join(out, page.raster))), page.raster_sha256)
        }
        assert.equal(result.pages.length, rasterFiles.size)
        return result
      })
    }
  }
  await verifySources()
} finally {
  driver.kill()
  await vite.close()
}
