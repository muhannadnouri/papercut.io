// @vitest-environment node
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import {
  join,
  resolve,
} from 'node:path'
import {
  afterAll,
  describe,
  expect,
  it,
} from 'vitest'
import {
  browser,
  runBrowserFixture,
} from '../../tts/playAnywhere/browserCaptureFixture'

const directory = mkdtempSync(join(tmpdir(), 'papercut-search-layout-'))
const css = ['SearchTab.css', 'SearchOptionMenu.css']
  .map(file => readFileSync(resolve('src/components/SearchTab', file), 'utf8')).join('\n')
afterAll(() => rmSync(directory, {
  recursive: true,
  force: true,
}))

describe.skipIf(!browser)('Search selector layout in Chromium', () => {
  it.each([
    [280, 16, 'ltr'], [352, 16, 'ltr'], [280, 24, 'rtl'], [352, 24, 'rtl'],
  ])('keeps tabs clear of the trigger with and without subgrid at %ipx/%ipx/%s', async (width, font, direction) => {
    const [keyword, conceptual, matchingLabel, mapLabel] = direction === 'rtl'
      ? ['الكلمات المفتاحية', 'المفاهيمي', 'جميع الكلمات', 'خريطة المقاطع']
      : ['Keyword', 'Conceptual', 'All Words', 'Passage Map']
    // Disable the subgrid declaration and activate the real fallback to model unsupported engines.
    const fallback = css.replace('grid-template-columns: subgrid;', 'grid-template-columns: none;')
      .replace('@supports not (grid-template-columns: subgrid)', '@supports (display: grid)')
    const frame = join(directory, 'selector.html')
    writeFileSync(frame, `<!doctype html><html dir="${direction}"><meta charset="utf-8">
      <style>*{box-sizing:border-box}html{font-size:${font}px}body{margin:0}</style>
      <style id="selector-css">${css}</style>
      <div class="search-result-selector" data-menu="keyword">
        <div class="search-result-tabs" role="tablist">
          <div class="search-result-tab search-keyword-tab" role="tab"><span class="search-mode-label"><span dir="auto">${keyword}</span><span class="search-mode-value" dir="auto">${matchingLabel}</span></span></div>
          <div class="search-result-tab search-conceptual-tab" role="tab"><span class="search-mode-label"><span dir="auto">${conceptual}</span><span class="search-mode-value" dir="auto" hidden>${mapLabel}</span></span></div>
        </div>
        <div class="search-keyword-menu"><button class="search-option-trigger" aria-label="Matching">⌄</button></div>
        <div class="search-conceptual-menu" hidden><button class="search-option-trigger" aria-label="Conceptual view">⌄</button></div>
      </div>
      <script>
        const selector=document.querySelector('.search-result-selector');
        const tabs=[...document.querySelectorAll('[role="tab"]')];
        const menus=[...document.querySelectorAll('.search-keyword-menu,.search-conceptual-menu')];
        const box=e=>e.getBoundingClientRect();
        const results=[];
        for(const sheet of [${JSON.stringify(css)},${JSON.stringify(fallback)}]){
          document.querySelector('#selector-css').textContent=sheet;
          for(const menu of ['keyword','conceptual','none']){
            selector.dataset.menu=menu;
            const active=['keyword','conceptual'].indexOf(menu);
            menus.forEach((element,index)=>{element.hidden=index!==active;tabs[index].querySelector('.search-mode-value').hidden=index!==active;});
            const s=box(selector),rects=tabs.map(box);
            const t=active<0 ? null : box(menus[active].firstElementChild);
            const tab=rects[active];
            results.push({menu,overlap:!!t && rects.some(b=>b.left<t.right-.5 && b.right>t.left+.5),
              within:[...rects,...(t?[t]:[])].every(b=>b.left>=s.left-.5 && b.right<=s.right+.5),
              adjacent:!t || Math.abs(document.dir==='rtl' ? t.right-tab.left : t.left-tab.right)<1,
              triggerWidth:t?.width,triggerHeight:t?.height,overflow:document.documentElement.scrollWidth>innerWidth});
          }
        }
        parent.postMessage({type:'capture-result',result:{cases:results}},'*');
      </script></html>`)
    const result = await runBrowserFixture(directory, frame, Number(width))
    const cases = result.cases as Array<{ menu: string;
      adjacent: boolean;
      overlap: boolean;
      within: boolean;
      triggerWidth: number;
      triggerHeight: number;
      overflow: boolean }>
    expect(cases).toHaveLength(6)
    for (const measurement of cases) {
      expect(measurement).toMatchObject({
        overlap: false,
        within: true,
        adjacent: true,
        overflow: false,
      })
      if (measurement.menu !== 'none') {
        expect(measurement.triggerWidth).toBeGreaterThanOrEqual(44)
        expect(measurement.triggerHeight).toBeGreaterThanOrEqual(44)
      }
    }
  }, 30_000)
})
