// @vitest-environment node
import {
  mkdtempSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import {
  join,
  resolve,
} from 'node:path'
import { build } from 'vite'
import {
  expect,
  it,
} from 'vitest'
import {
  browser,
  runBrowserFixture,
} from '../../tts/playAnywhere/browserCaptureFixture'

it.skipIf(!browser)('preserves the reading position across appends, lazy paging, and completion in Chromium', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'papercut-live-reader-'))
  try {
    writeFileSync(join(dir, 'index.html'), '<!doctype html><meta charset="utf-8"><div id="root"></div><script type="module" src="./entry.tsx"></script>')
    writeFileSync(join(dir, 'entry.tsx'), `
      import {createRoot} from ${JSON.stringify(resolve('node_modules/react-dom/client.js'))}
      import {LiveDraftDialog} from ${JSON.stringify(resolve('src/translation/components/LiveDraftDialog.tsx'))}
      import {changeAppLocale} from ${JSON.stringify(resolve('src/i18n/index.ts'))}
      import ${JSON.stringify(resolve('src/index.css'))}
      import ${JSON.stringify(resolve('src/translation/components/TranslationPanel.css'))}
      import ${JSON.stringify(resolve('src/tts/components/AudiobooksPanel.css'))}
      const frame = () => new Promise(requestAnimationFrame)
      const pane = () => document.querySelector('.translation-live-reader')
      async function waitFor(check) { while (!check()) await frame() }
      async function read() {
        await changeAppLocale('en')
        let count = 31, job = "job", delayPages = false, saved
        const requests = []
        window.__TAURI_INTERNALS__ = {invoke: async (command, {offset, limit}) => {
          if (command !== 'translation_live_draft_page') throw Error(command)
          requests.push([offset,limit])
          if (delayPages) await new Promise(resolve => setTimeout(resolve, 80))
          return {total: count, blocks: Array.from({length: Math.min(limit, count-offset)}, (_,i) => ({
            sectionOrdinal: offset+i, readerPassagePath: 'p:nth-of-type('+(offset+i+1)+')', language:'en',
            listMarker: offset+i===30 ? '8.' : offset+i===31 ? '•' : undefined,
            retained: offset+i===39, formattingReview:false, runs:[{bold:true, text: (offset+i===38?'Á 👩‍💻 ':'')+'Passage '+(offset+i)+' '+ 'Long paragraph. '.repeat(45)}]
          }))}
        }}
        const root = createRoot(document.querySelector('#root'))
        const render = (active = true) => root.render(<>
          <LiveDraftDialog key={job} active={active} jobId={job} total={count} savedUrl={active ? undefined : '/saved.html'}
            onCancelTranslation={async()=>{}} onOpenSaved={(url,target)=>{saved=[url,target.readerPassagePath]}} />
          <div className="audiobooks-panel"><button className="panel-toggle">Audio</button></div>
          <div className="translation-progress-meter" data-progress-sweeping=""><span style={{width:'40%'}} /></div>
          <div className="audio-progress-meter"><span style={{width:'40%'}} /></div>
        </>)
        render()
        await waitFor(() => document.querySelector('.translation-live-trigger'))
        document.querySelector('.translation-live-trigger').click()
        await waitFor(() => pane()?.children.length === count)
        const noHistoryReveal = !pane().querySelector('.translation-live-character')
        const dialog = () => document.querySelector('.translation-live-dialog')
        const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches
        const entered = getComputedStyle(dialog()).animationName === 'none' && getComputedStyle(dialog().parentElement).animationName === 'none'
        const focusEntered = dialog().contains(document.activeElement)
        document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))
        await frame()
        const exiting = !dialog()
        await waitFor(() => !dialog())
        const restored = document.activeElement === document.querySelector('.translation-live-trigger')
        document.querySelector('.translation-live-trigger').click()
        await waitFor(() => pane()?.children.length === count)
        const colors = []
        for (const theme of ['light','dark']) {
          document.documentElement.dataset.theme = theme
          const track = document.querySelector('.translation-progress-meter')
          const audioTrack = document.querySelector('.audio-progress-meter')
          const bg = node => getComputedStyle(node).backgroundColor
          colors.push(bg(track) === bg(audioTrack) && bg(track.firstChild) === bg(audioTrack.firstChild) &&
            bg(track) !== bg(track.firstChild) && track.offsetHeight === audioTrack.offsetHeight &&
            track.offsetHeight >= 8 && Math.abs(track.firstChild.offsetWidth / track.offsetWidth - 0.4) < 0.01 &&
            (getComputedStyle(track.firstChild).transitionDuration === '0s') === reduced &&
            getComputedStyle(track, '::after').animationName === (reduced ? 'none' : 'progress-track-sweep') &&
            getComputedStyle(audioTrack, '::after').animationName === 'none')
        }
        pane().scrollTop += pane().children[3].getBoundingClientRect().top-pane().getBoundingClientRect().top
        const scrolled = pane().scrollTop
        dialog().querySelector('.app-dialog-close').click()
        await waitFor(() => !dialog())
        document.querySelector('.translation-live-trigger').click()
        await waitFor(() => pane()?.children.length === count)
        const reopened = scrolled > 0 && pane().scrollTop === scrolled
        const block = pane().children[3]
        const position = () => block.getBoundingClientRect().top - pane().getBoundingClientRect().top
        const before = position()
        const range = document.createRange()
        range.selectNodeContents(block)
        getSelection().removeAllRanges()
        getSelection().addRange(range)
        count = 38
        render()
        await waitFor(() => pane().children.length === 32)
        const stable = Math.abs(position()-before)<1 && getSelection().toString()===block.textContent
        pane().scrollTop = pane().scrollHeight
        await waitFor(() => pane().children.length === count)
        if (!pane().children[30].querySelector('p').textContent.startsWith('8. Passage 30') ||
            !pane().children[31].querySelector('p').textContent.startsWith('• Passage 31') ||
            pane().children[32].querySelector('bdi')) throw Error('Ordered and unordered list markers across pages')
        pane().scrollTop = pane().scrollHeight
        await frame()
        const latestVisible = pane().lastElementChild.getBoundingClientRect().top < pane().getBoundingClientRect().bottom
        const noBackfillReveal = !pane().querySelector('.translation-live-character')
        getSelection().removeAllRanges()
        async function append() {
          count++
          render()
          await waitFor(() => pane().children.length === count)
          return pane().lastElementChild
        }
        // An English translation keeps its reading order even in a right-to-left app.
        document.documentElement.dir = 'rtl'
        const arrived = await append()
        const characters = [...arrived.querySelectorAll('strong .translation-live-character')]
        const fullText = arrived.textContent === 'Á 👩‍💻 Passage 38 '+ 'Long paragraph. '.repeat(45)
        const followed = pane().scrollHeight - pane().clientHeight - pane().scrollTop < 2
        const height = arrived.offsetHeight
        const bounded = reduced ? characters.length===0 : characters.length>32 && characters.length<=64 && characters.every((letter, index) => {
          const style = getComputedStyle(letter)
          return style.animationName==='live-draft-type-in' && (index>=32 || [...new Intl.Segmenter().segment(letter.textContent)].length===1) && Math.abs(parseFloat(style.animationDelay)-index*0.045)<0.001 &&
            parseFloat(style.animationDuration)+parseFloat(style.animationDelay)<2.9
        })
        await Promise.all(arrived.getAnimations({subtree:true}).map(animation=>animation.finished))
        const visualOrder = reduced || characters.every((el,i) => {
          if (!i) return true
          const prev=characters[i-1].getClientRects()
          const a=prev[prev.length-1], b=el.getClientRects()[0]
          return b.top>a.top || (Math.abs(b.top-a.top)<1 && b.left>=a.left)
        })
        if (!visualOrder || getComputedStyle(arrived.querySelector('p')).direction!=='ltr') throw Error('English reading order')
        document.documentElement.dir = 'ltr'
        const stableHeight = height===arrived.offsetHeight
        pane().scrollTop = pane().scrollHeight
        const originalStatic = !(await append()).querySelector('.translation-live-character')
        pane().scrollTop = 0
        await frame()
        const awayStatic = !(await append()).querySelector('.translation-live-character') && pane().scrollTop === 0
        const jump = dialog().querySelector('.translation-live-jump')
        const canResume = Boolean(jump?.getAttribute('aria-label'))
        jump?.click()
        await frame()
        const resumed = pane().scrollHeight-pane().clientHeight-pane().scrollTop < 2
        pane().scrollTop = pane().scrollHeight
        const selection = document.createRange()
        selection.selectNodeContents(pane().lastElementChild)
        getSelection().addRange(selection)
        const selectedStatic = !(await append()).querySelector('.translation-live-character')
        dialog().querySelector('.app-dialog-close').click()
        await waitFor(() => !dialog())
        document.querySelector('.translation-live-trigger').click()
        await waitFor(() => pane()?.children.length===count)
        const reopenStatic = !pane().querySelector('.translation-live-character')
        const resumeBlock = pane().children[3]
        pane().scrollTop += resumeBlock.getBoundingClientRect().top-pane().getBoundingClientRect().top
        selection.selectNodeContents(resumeBlock)
        getSelection().removeAllRanges()
        getSelection().addRange(selection)
        render(false)
        await waitFor(() => saved)
        // Opening late in a book-sized draft must not fetch thousands of historical passages.
        job = 'large'
        count = 8192
        requests.length = 0
        render()
        await waitFor(() => !dialog())
        document.querySelector('.translation-live-trigger').click()
        const latestLoaded = () => pane()?.lastElementChild?.dataset.readerPath === 'p:nth-of-type('+count+')'
        const atEnd = () => pane().scrollHeight - pane().clientHeight - pane().scrollTop < 2
        await waitFor(latestLoaded)
        const lateOpen = requests.length === 1 && requests[0][0] === count-32 && pane().children.length === 32 && atEnd()
        pane().style.fontSize = '20px'
        await frame()
        await frame()
        if (!atEnd()) throw Error('Lost latest passage after text reflow')
        for (let i=0; i<6; i++) {
          count += 32
          render()
          await waitFor(latestLoaded)
          if (!atEnd() || pane().children.length > 96) throw Error('Unbounded or detached live tail')
        }
        count++
        render()
        await waitFor(latestLoaded)
        pane().scrollTop = 0
        const firstRow = pane().firstElementChild
        const historySelection = document.createRange()
        historySelection.selectNodeContents(firstRow)
        getSelection().removeAllRanges()
        getSelection().addRange(historySelection)
        await waitFor(() => dialog().querySelector('.translation-live-jump'))
        count++
        render()
        await frame()
        await waitFor(() => pane().getAttribute('aria-busy') === 'false')
        if (!firstRow.isConnected || getSelection().toString() !== firstRow.textContent) throw Error('Lost selected history')
        getSelection().removeAllRanges()
        delayPages = true
        dialog().querySelector('.translation-live-jump').click()
        await waitFor(latestLoaded)
        if (!atEnd() || dialog().querySelector('.translation-live-jump')) throw Error('Jump stopped before pending passage')
        delayPages = false
        pane().scrollTop = 0
        await waitFor(() => dialog().querySelector('.translation-live-jump'))
        for (let i=0; i<4; i++) {
          const priorFirst = pane().firstElementChild.dataset.readerPath
          dialog().querySelector('.translation-live-earlier').click()
          await waitFor(() => pane().firstElementChild.dataset.readerPath !== priorFirst)
          if (pane().children.length > 96 || pane().scrollTop !== 0) throw Error('Earlier page is unbounded or hidden')
        }
        const previousLast = pane().lastElementChild
        pane().scrollTop = pane().scrollHeight
        await frame()
        await waitFor(() => pane().lastElementChild !== previousLast)
        const historyAccessible = document.activeElement === pane() && previousLast.isConnected &&
          previousLast.getBoundingClientRect().bottom >= pane().getBoundingClientRect().top && pane().children.length <= 96
        const priorRequests = requests.length
        count += 2000
        render()
        await frame()
        dialog().querySelector('.translation-live-jump').click()
        await waitFor(latestLoaded)
        const jumpedDirectly = requests.length-priorRequests <= 2 && pane().children.length === 32 && atEnd()
        parent.postMessage({type:'capture-result', result:{lateOpen, historyAccessible, jumpedDirectly, followed, canResume, resumed, reduced, stable, latestVisible, saved, colors, entered, exiting, restored, focusEntered, reopened,
          noHistoryReveal, noBackfillReveal, fullText, bounded, stableHeight, originalStatic, awayStatic, selectedStatic, reopenStatic}}, '*')
      }
      read()
    `)
    await build({
      root: dir,
      configFile: false,
      logLevel: 'silent',
      base: './',
      resolve: { alias: { 'react/jsx-runtime': resolve('node_modules/react/jsx-runtime.js') } },
      esbuild: {
        jsx: 'automatic',
        jsxDev: false,
      },
    })
    for (const reduced of [false, true]) {
      expect(await runBrowserFixture(dir, join(dir, 'dist/index.html'), 800, undefined, undefined, undefined, reduced)).toEqual({
        lateOpen: true,
        historyAccessible: true,
        jumpedDirectly: true,
        followed: true,
        canResume: true,
        resumed: true,
        noHistoryReveal: true,
        noBackfillReveal: true,
        fullText: true,
        bounded: true,
        stableHeight: true,
        originalStatic: true,
        awayStatic: true,
        selectedStatic: true,
        reopenStatic: true,
        reduced,
        entered: true,
        exiting: true,
        restored: true,
        reopened: true,
        focusEntered: true,
        stable: true,
        latestVisible: true,
        saved: ['/saved.html', 'p:nth-of-type(4)'],
        colors: [true, true],
      })
    }
  } finally {
    rmSync(dir, {
      recursive: true,
      force: true,
    })
  }
}, 30_000)
