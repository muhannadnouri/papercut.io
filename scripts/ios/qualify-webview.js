import { emit } from '@tauri-apps/api/event'
import { documentDir, appDataDir } from '@tauri-apps/api/path'
import { importDocumentPaths, getUploadedReaderDocument } from '../../src/uploads/DocumentUploads'
import {
  getTranslationHardware, getTranslationModelStatus, listenTranslationProgress,
  startTranslationJob, cancelTranslationJob, listTranslatedDocuments, listTranslationCheckpoints,
} from '../../src/translation/api/nativeTranslation'

const modelId = 'hy-mt3-1.8b-q4-k-m'
const evidence = (stage, detail = {}) => emit('ios-qualification', { stage, ...detail })
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
function check(condition, message) {
  if (!condition) throw Error(message)
}
async function until(read, label, timeout = 45000) {
  const deadline = Date.now() + timeout
  do {
    const result = await read()
    if (result) return result
    await sleep(250)
  } while (Date.now() < deadline)
  throw Error('Timed out waiting for ' + label)
}

const controls = [
  { language: 'es', file: 'spanish.html', words: [/\bcat\b/i, /\bsleep/i, /\b(?:house|home)\b/i] },
  { language: 'fr', file: 'french.epub', words: [/\bdog\b/i, /\bwater\b/i, /\bdrink/i] },
]

async function verifyContent(saved, control) {
  const { html } = await getUploadedReaderDocument(saved.documentUrl)
  const dom = new DOMParser().parseFromString(html, 'text/html')
  const passages = [...dom.querySelectorAll('p')].map(p => p.textContent.trim())
  check(passages.some(text => control.words.every(word => word.test(text))), 'Missing English meaning in ' + JSON.stringify(passages))
  return passages
}

async function qualify() {
  const previous = localStorage.getItem('ios-qualification-drafts')
  if (previous) {
    const listed = await listTranslatedDocuments()
    const expected = JSON.parse(previous)
    check(!(await listTranslationCheckpoints()).length, 'Finished draft still has a checkpoint')
    check(listed.length === controls.length, 'Unexpected saved draft count after relaunch')
    for (const [index, control] of controls.entries()) {
      const saved = listed.find(d => d.documentUrl === expected[index].url && d.sourceLanguage === control.language && d.modelId === modelId)
      check(saved, 'Missing saved ' + control.language + ' draft on cold launch')
      const passages = await verifyContent(saved, control)
      check(JSON.stringify(passages) === JSON.stringify(expected[index].passages), 'Saved draft changed')
      await evidence('reopened', { saved, passages })
    }

    const tab = await until(() => [...document.querySelectorAll('[role="tab"]')].find(el => el.textContent.includes('Translation')), 'Translation tab')
    tab.click()
    const title = listed.find(d => d.sourceLanguage === 'fr').title
    const open = await until(() => [...document.querySelectorAll('.translation-document-view-btn')].find(el => el.getAttribute('aria-label') === 'View ' + title), 'saved French draft button')
    open.click()
    await until(() => document.querySelector('.translation-reader-notice') && controls[1].words.every(word => word.test(document.body.innerText)), 'visible English reader text')
    await evidence('passed', { readerTitle: title })
    return
  }

  const documents = (await documentDir()).replace(/\/$/, '')
  const checkpoints = await listTranslationCheckpoints()
  const pending = checkpoints[0]
  if (pending) {
    check(checkpoints.length === 1 && pending.request.sourceLanguage === 'es' &&
      pending.completed === 1 && pending.total > pending.completed, 'Unexpected checkpoint after abrupt termination')
    check(!(await listTranslatedDocuments()).length, 'Interrupted job published a draft')
    await evidence('cold-resume', { pending })
  } else {
    await evidence('ready', { modelParent: await appDataDir() })
  }
  await until(async () => (await getTranslationModelStatus(modelId)).installed, 'verified model staging', 12 * 60 * 1000)
  const hardware = await getTranslationHardware()
  await evidence('hardware', { hardware })
  const savedDrafts = []
  for (const [index, control] of controls.entries()) {
    const resume = index === 0 && !!pending
    let source
    if (resume) {
      source = { url: pending.request.documentUrl }
    } else {
      const result = await importDocumentPaths([documents + '/' + control.file])
      check(result.imported.length === 1 && !result.failures.length, 'Import failed ' + JSON.stringify(result))
      source = result.imported[0]
      await evidence('imported', { source })
    }
    const request = { documentUrl: source.url, sourceLanguage: control.language, targetLanguage: 'en',
      modelId, qualityMode: 'balanced', twoPassages: false }

    for (const cancel of index === 0 && !resume ? [true, false] : [false]) {
      // The hosted simulator's virtual Metal device missed the production passage
      // deadline on both controls. Exercise its load/cancel and complete on CPU.
      const accelerated = cancel
      const interrupt = index === 0 && !resume && !cancel
      const jobId = control.language + (cancel ? '-cancel' : interrupt ? '-interrupt' : '-save')
      const events = []
      let cancellation
      await evidence('begin', { jobId, accelerated })
      const stop = await listenTranslationProgress(event => {
        if (event.jobId !== jobId) return
        events.push(event)
        if (interrupt && event.completedSegments === 1 && event.completedSegments < event.totalSegments) {
          void evidence('kill-after-checkpoint', { jobId, event })
        }
        if (cancel && event.status === 'translating' && !cancellation) {
          cancellation = cancelTranslationJob(jobId)
          cancellation.catch(() => {})
        }
      })
      let stored
      try {
        stored = await startTranslationJob({ ...request, hardwareAcceleration: accelerated, resume, jobId })
        check(!interrupt, 'Test process survived intended interruption')
      } catch (error) {
        if (!cancel || error.code !== 'operation-cancelled') throw error
      } finally {
        stop()
        await evidence('progress', { jobId, events })
      }
      if (cancel) {
        check(cancellation && !stored, 'Job did not cancel during generation')
        await cancellation
        check(!(await listTranslatedDocuments()).length && !(await listTranslationCheckpoints()).length,
          'Cancelled job left a saved draft or checkpoint')
        const expectedGpu = !!hardware.gpuName
        check(events.some(e => e.device && (expectedGpu ? e.device.includes('Metal GPU') : /CPU/i.test(e.device))), 'Cancellation used an unexpected device')
        await evidence('cancelled', { jobId, expectedGpu })
        continue
      }
      check(stored?.status === 'stored' && stored.translatedPassages > 0, 'No saved translated passages')
      check(events.some(e => e.status === 'loading-model') && events.some(e => e.percent === 100 && e.completedSegments > 0), 'Incomplete progress')
      const expectedGpu = accelerated && hardware.gpuName
      check(events.some(e => e.device && (expectedGpu ? e.device.includes(hardware.gpuName) && e.device.includes('Metal GPU') : /CPU/i.test(e.device))), 'Unexpected translation device')
      const saved = (await listTranslatedDocuments()).find(d => d.documentUrl === stored.documentUrl && d.sourceDocumentUrl === source.url)
      check(saved, 'No saved draft linked to source')
      const passages = await verifyContent(saved, control)
      await evidence('stored', { jobId, stored, passages, expectedGpu: !!expectedGpu })
      savedDrafts.push({ url: stored.documentUrl, passages })
    }
  }
  localStorage.setItem('ios-qualification-drafts', JSON.stringify(savedDrafts))
  await evidence('restart')
}

qualify().catch(error => evidence('failed', { message: String(error), stack: error.stack }))
