// Attach PDF.js painting evidence to existing frozen captures.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { join, resolve, sep } from 'node:path'
import { getDocument, OPS } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { pdfTextVisibility } from '../../../src/pdf/ocr/pdfTextVisibility.ts'

const [, , capture, corpus] = process.argv
assert(capture && corpus, 'usage: node native_visibility.mjs <capture> <frozen corpus>')
const manifest = JSON.parse(await readFile(new URL('../fixtures/manifest.json', import.meta.url), 'utf8'))
const index = join(capture, 'browser-rasters.json')
const data = JSON.parse(await readFile(index, 'utf8'))
for (const entry of manifest.fixtures) {
  const pages = data.pages.filter(page => page.id === entry.id)
  if (!pages.length) {
    continue
  }
  const bytes = await readFile(join(corpus, entry.path))
  assert.equal(createHash('sha256').update(bytes).digest('hex'), entry.sha256, entry.id)
  const task = getDocument({
    data: new Uint8Array(bytes),
    standardFontDataUrl: resolve('node_modules/pdfjs-dist/standard_fonts') + sep,
    wasmUrl: resolve('node_modules/pdfjs-dist/wasm') + sep,
  })
  try {
    const pdf = await task.promise
    for (const record of pages) {
      const page = await pdf.getPage(record.index + 1)
      record.text_visibility = pdfTextVisibility(await page.getOperatorList(), OPS)
      page.cleanup()
    }
  } finally {
    await task.destroy()
  }
}
await writeFile(index, JSON.stringify(data, null, 2) + '\n')
