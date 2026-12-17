import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { click, tab } from '../smoke-reading-fixture.mjs'

const title = 'Translation Smoke Draft'
const row = '.translation-document-item'
const draftButton = `${row} .saved-item-main`
const coverage = `${row} .translation-document-coverage`
const menu = `${row} button[aria-label="More Actions"]`
const retry = '//*[@role="menuitem" and contains(., "Retry (1)")]'

// The native GTK chooser is outside WebDriver's DOM. Run only in the smoke worker's own Xvfb session.
function chooseFile(dialog, path) {
  const run = (...args) => execFileSync('xdotool', args, { encoding: 'utf8', timeout: 12000 }).trim()
  const id = run('search', '--sync', '--onlyvisible', '--name', `^${dialog}$`).split('\n')[0]
  run('windowfocus', '--sync', id, 'sleep', '0.3', 'key', 'ctrl+l', 'sleep', '0.2', 'key', 'ctrl+a')
  run('type', '--clearmodifiers', path)
  run('sleep', '0.3', 'key', 'Return')
}

// Restore a real saved draft and use the same Retry action as an existing installation.
async function retrySavedDraft(browser, progress) {
  const library = resolve(process.env.PAPERCUT_SMOKE_LIBRARY)
  const model = resolve(process.env.PAPERCUT_TRANSLATION_SMOKE_MODEL)
  const target = join(process.env.XDG_DATA_HOME, 'io.papercut.desktop', 'translation', 'models',
    'hy-mt3-1.8b-q4-k-m', 'Hy-MT3-1.8B-Q4_K_M.gguf')
  mkdirSync(dirname(target), { recursive: true })
  copyFileSync(model, target)

  progress('restore the synthetic saved draft through the native Library picker')
  await browser.execute(() => {
    window.translationSmokeImport = 'pending'
    window.__TAURI_INTERNALS__.invoke('library_transfer_import').then(
      receipt => { window.translationSmokeImport = receipt ? 'done' : 'cancelled' },
      error => { window.translationSmokeImport = JSON.stringify(error) },
    )
  })
  chooseFile('Import Papercut Library', library)
  await browser.waitUntil(async () => await browser.execute(() => window.translationSmokeImport) !== 'pending')
  assert.equal(await browser.execute(() => window.translationSmokeImport), 'done')
  // Entering Translate loads the freshly restored inventory through normal IPC.
  await click(browser, tab('Translate'))
  await browser.$(draftButton).waitForDisplayed()
  assert.match(await browser.$(draftButton).getAttribute('aria-label'), /Translation Smoke Draft/)
  await click(browser, menu)
  await click(browser, retry)
  progress('run exactly one eligible passage with the pinned local model')
  await browser.waitUntil(async () => (await browser.$(coverage).getText()) === 'English Draft',
  { timeout: 120000, timeoutMsg: 'Expected the retry to save an English draft' })
}

// A second process verifies persisted markup and the portable representation independently.
async function reopenAndExport(browser, progress) {
  progress('reopen the draft in a fresh app process and inspect the same anchor')
  await click(browser, tab('Translate'))
  await click(browser, draftButton)
  const passage = await browser.$('.document-html-content p[lang="en"]:has(#end)')
  await passage.waitForDisplayed()
  assert.match(await passage.getText(), /\bblue\b.*\bdoor\b|\bdoor\b.*\bblue\b/i)
  assert.ok(await browser.$('//p[normalize-space(.)="Sentinel English paragraph."]').isExisting())
  assert.ok(await browser.$('.document-html-content a[href="#end"]').isExisting())
  await click(browser, '.doc-header .back-button')
  await click(browser, tab('Translate'))
  await click(browser, menu)
  assert.equal(await browser.$('//*[@role="menuitem" and contains(., "Retry (")]').isExisting(), false)

  progress('export the reviewed draft through the actual Save dialog')
  const zip = join(process.env.XDG_CACHE_HOME, 'translation-and-original.zip')
  await click(browser, `[role="menuitem"][aria-label^="Export"][aria-label*="${title}"]`)
  chooseFile('Export translation and original', zip)
  await browser.waitUntil(() => existsSync(zip), { timeout: 15000, timeoutMsg: 'Expected the native ZIP save' })
  const extract = name => execFileSync('unzip', ['-p', zip, name], { encoding: 'utf8' })
  const english = extract('english.html')
  assert.match(english, /id="end"/)
  assert.match(english, /href="#end"/)
  assert.match(english, /Sentinel English paragraph\./)
  assert.match(english, /blue.*door|door.*blue/i)
  assert.match(extract('original.html'), /La puerta azul está abierta\./)
}

export const phases = [retrySavedDraft, reopenAndExport]
