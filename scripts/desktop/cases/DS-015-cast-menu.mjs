import assert from 'node:assert/strict'
import {
  importBundle,
  target,
} from '../smoke-playback-fixture.mjs'
import {
  click,
  openFromLibrary,
  pasteReadingFixture,
} from '../smoke-reading-fixture.mjs'

// No TV is needed: CI runners have none, so this checks the menu around the search,
// not a cast. Casting itself is covered by the owner's Stage 6 QA on a real device.
const castButton = '.audio-controls .cast-button'
const panel = '.cast-panel'
const showRow = '//label[contains(@class,"cast-switch-row") and .//span[normalize-space(.)="Show Background"]]'
const animateInput = '//label[contains(@class,"cast-switch-row") and .//span[normalize-space(.)="Animate Background"]]//input'
// Any answer from the native search counts; which one depends on the runner's network.
const searchAnswers = [
  'Looking for Cast devices on your network',
  'No Cast devices found.',
  'Casting isn\'t available on this device yet.',
  'Couldn\'t search for Cast devices.',
  'Papercut needs permission to find devices',
]

async function openCastMenu(browser) {
  await click(browser, castButton)
  await browser.$(panel).waitForDisplayed()
  return browser.$(panel)
}

/** Escape closes the menu and puts focus back on the cast button (react-aria restores it a frame later). */
async function closeWithEscape(browser) {
  await browser.keys('Escape')
  await browser.$(panel).waitForDisplayed({ reverse: true })
  await browser.waitUntil(() => browser.execute(selector => document.activeElement?.matches(selector), castButton),
    { timeoutMsg: 'Expected focus back on the cast button after Escape' })
}

/** A pasted document has no saved audio: the menu says to save first instead of searching. */
async function unsavedDocument(browser, progress) {
  await pasteReadingFixture(browser, progress)
  progress('open the cast menu on unsaved text')
  const menu = await openCastMenu(browser)
  await browser.waitUntil(async () => (await menu.getText()).includes('Save this audiobook to cast it.'),
    { timeoutMsg: 'Expected the save-first hint for a document without saved audio' })
  await closeWithEscape(browser)
}

/** A saved audiobook gets a device search, and the TV background switches work and save. */
async function savedAudiobook(browser, progress, { application }) {
  await importBundle(browser, progress, application, 'Harbor Signals', target)
  progress('open the cast menu on a saved audiobook')
  const menu = await openCastMenu(browser)
  let text
  await browser.waitUntil(async () => {
    text = await menu.getText()
    return searchAnswers.some(answer => text.includes(answer)) || await browser.$('.cast-device').isExisting()
  }, { timeoutMsg: 'Expected a device search state in the cast menu' })
  assert.ok(!text.includes('Save this audiobook to cast it.'), 'A saved audiobook must not ask to be saved')
  progress('search state: ' + text.split('\n').find(line => searchAnswers.some(answer => line.includes(answer))))

  progress('turn the TV background off')
  await click(browser, showRow)
  const animate = await browser.$(animateInput)
  await browser.waitUntil(async () => !(await animate.isEnabled()) && !(await animate.isSelected()),
    { timeoutMsg: 'Expected Animate Background off and disabled while the background is hidden' })
  const saved = await browser.execute(() => JSON.parse(localStorage.getItem('papercut.cast.tvBackground.v1') ?? 'null'))
  assert.equal(saved?.show, false, 'Expected the background choice to be saved')
  await closeWithEscape(browser)
}

/** After a restart the background choice still holds (each phase is a fresh launch). */
async function afterRestart(browser, progress) {
  progress('reopen the pasted document after restart')
  await openFromLibrary(browser)
  await openCastMenu(browser)
  assert.equal(await browser.$(showRow + '//input').isSelected(), false, 'Expected Show Background to stay off')
  await closeWithEscape(browser)
}

export const phases = [unsavedDocument, savedAudiobook, afterRestart]
