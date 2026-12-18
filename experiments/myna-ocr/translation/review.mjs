import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { JSDOM } from 'jsdom'

assert(process.argv[2], 'Usage: node review.mjs <translation panel>')
const root = resolve(process.argv[2])
const fixtures = JSON.parse(await readFile(join(root, 'inputs.json')))
const digest = bytes => createHash('sha256').update(bytes).digest('hex')
const text = element => element.textContent.replace(/\s+/g, ' ').trim()
const dom = bytes => new JSDOM(bytes.toString('utf8')).window.document
const table = doc => [...doc.querySelectorAll('table')].map(table =>
  [...table.rows].map(row => [...row.cells].map(cell => ({
    kind: cell.localName, colspan: cell.colSpan, rowspan: cell.rowSpan, text: text(cell),
  }))))
const shape = doc => table(doc).map(rows => rows.map(row => row.map(({ text, ...cell }) => cell)))
const images = doc => [...doc.images].map(image => image.getAttribute('src'))
const notes = doc => [...doc.querySelectorAll('a[role="doc-noteref"]')].map(link => {
  const href = link.getAttribute('href')
  return { marker: text(link), href, resolves: Boolean(href?.startsWith('#') && doc.getElementById(href.slice(1))) }
})
const headings = doc => [...doc.querySelectorAll('h1,h2,h3,h4,h5,h6')]
  .map(heading => ({ tag: heading.localName, text: text(heading) }))
const passages = doc => [...doc.querySelectorAll('p')]
  .filter(p => !p.closest('[translate="no"], .translation-note, details'))
  .map(text)
const retained = doc => [...doc.querySelectorAll('[data-papercut-retention-reason]')].map(node => ({
  text: text(node), reason: node.dataset.papercutRetentionReason,
}))

const summary = []
const links = { es: [], fr: [] }
for (const item of fixtures) {
  const { language, arm } = item
  const folder = join(root, language, arm)
  const saved = JSON.parse(await readFile(join(folder, 'receipt.json')))
  const original = await readFile(join(folder, 'input.html'))
  assert.equal(digest(original), item.input_sha256)
  assert.equal(digest(await readFile(join(root, language, 'original.pdf'))), item.pdf_sha256)
  const source = dom(await readFile(join(folder, 'source.html')))
  const draft = dom(await readFile(join(folder, 'reopened.html')))
  const zip = filename => execFileSync('unzip', ['-p', join(folder, 'pair.zip'), filename])
  const exported = zip('english.html')
  const exportedOriginal = zip('original.html')
  const english = dom(exported)
  assert.deepEqual(exportedOriginal, original)
  assert.equal(draft.documentElement.lang, 'en')
  assert.equal(english.documentElement.lang, 'en')
  assert.equal(english.querySelector('.translation-note a')?.getAttribute('href'), 'original.html')
  assert.deepEqual(shape(draft), shape(source))
  assert.deepEqual(shape(english), shape(draft))
  assert.deepEqual(table(english), table(draft))
  assert.deepEqual(headings(english), headings(draft))
  assert.deepEqual(images(english), images(draft))
  assert.deepEqual(images(draft), images(source))
  const recovery = saved.events.filter(row => row.status === 'recovering')
  const last = saved.events.at(-1)
  summary.push({
    ...item, request: saved.request, weightsSha256: saved.weightsSha256, device: last.device,
    elapsedMs: last.elapsedMs, translated: saved.response.translatedPassages,
    retained: retained(draft), retryable: saved.info.retryableOriginals,
    protected: saved.response.preKeptFragments,
    recoveryPassages: [...new Set(recovery.map(row => row.completedSegments))],
    formattingReviews: draft.querySelectorAll('[data-papercut-formatting-review="true"]').length,
    sourceHeadings: headings(source), headings: headings(draft), passages: passages(draft),
    sourceTable: table(source), table: table(draft),
    sourceNotes: notes(source), notes: notes(draft), exportedNotes: notes(english),
    exportHasSourcePreview: images(english).some(value => value.startsWith('data:image/png;base64,')),
  })
  await writeFile(join(folder, 'english.html'), exported)
  await writeFile(join(folder, 'original.html'), exportedOriginal)
  const path = language + '/' + arm
  const label = { reference: 'Ground-truth HTML', extraction: 'Current extraction', myna: 'Myna reading copy' }[arm]
  links[language].push(
    `<li>${label} · <a href="${path}/english.html">English draft</a> · <a href="${path}/original.html">Input HTML</a> · <a href="${path}/pair.zip">Papercut export ZIP</a></li>`,
  )
}
await writeFile(join(root, 'review.json'), JSON.stringify(summary, null, 2) + '\n')
await writeFile(join(root, 'index.html'), `<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Papercut translation review</title>
<style>body{font:1rem/1.6 system-ui,sans-serif;max-width:52rem;margin:auto;padding:1rem}</style>
<h1>PDF reading-copy translation review</h1>
<p>Each English draft is the HTML from Papercut’s paired export.</p>
<h2>Spanish to English</h2><p><a href="es/original.pdf">Source PDF</a></p><ul>${links.es.join('')}</ul>
<h2>French to English</h2><p><a href="fr/original.pdf">Source PDF</a></p><ul>${links.fr.join('')}</ul>
<p><a href="review.json">Verification data</a></p>
</html>\n`)
console.log(`Verified ${summary.length} paired exports. Open ${join(root, 'index.html')}.`)
