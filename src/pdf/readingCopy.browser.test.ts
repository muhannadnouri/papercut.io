// @vitest-environment node
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  expect,
  it,
} from 'vitest'
import {
  browser,
  runBrowserFixture,
} from '../test/browser/browserCaptureFixture'

it.skipIf(!browser)('keeps long footnote text inside either edge of a mobile reading copy', async () => {
  const directory = mkdtempSync(join(tmpdir(), 'reading-copy-'))
  try {
    const frame = join(directory, 'notes.html')
    const css = readFileSync('src-tauri/src/document_export/pdf/reading-copy.css', 'utf8')
    // RTL overflow on the right can be unreachable even when scrollWidth fits.
    writeFileSync(frame, `<!doctype html><meta charset="utf-8">
      <meta name="viewport" content="width=device-width, initial-scale=1">
      <style>${css}</style>
      <aside role="doc-footnote" dir="auto">https://example.org/${'abc'.repeat(32)}</aside>
      <aside role="doc-footnote" dir="rtl" lang="und-Arab">المصدر ${'١٢٣٤٥٦'.repeat(20)}</aside>
      <script>
        const clipped = []
        for (const dir of ['ltr', 'rtl']) {
          document.documentElement.dir = dir
          for (const note of document.querySelectorAll('aside')) {
            const range = document.createRange()
            range.selectNodeContents(note)
            const {left, right} = range.getBoundingClientRect()
            if (left < 0 || right > 320) clipped.push({dir, left, right})
          }
        }
        postMessage({type: 'capture-result', result: {clipped}})
      </script>`)
    expect(await runBrowserFixture(directory, frame, {
      mobile: true,
      width: 320,
    })).toEqual({ clipped: [] })
  } finally {
    rmSync(directory, {
      recursive: true,
      force: true,
    })
  }
})
