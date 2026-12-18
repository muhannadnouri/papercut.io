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
} from '../tts/playAnywhere/browserCaptureFixture'

it.skipIf(!browser)('guides the real transfer dialog through the wizard on desktop and enlarged RTL mobile', async () => {
  const directory = mkdtempSync(join(tmpdir(), 'papercut-transfer-wizard-'))
  try {
    writeFileSync(join(directory, 'index.html'), '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><div id="root"></div><script type="module" src="./entry.tsx"></script>')
    writeFileSync(join(directory, 'entry.tsx'), `
      import {createRoot} from ${JSON.stringify(resolve('node_modules/react-dom/client.js'))};
      import {LibraryTransferDialog} from ${JSON.stringify(resolve('src/library-transfer/LibraryTransferDialog.tsx'))};
      import {LocaleProvider} from ${JSON.stringify(resolve('src/i18n/LocaleProvider.tsx'))};
      import {changeAppLocale} from ${JSON.stringify(resolve('src/i18n/index.ts'))};
      import ${JSON.stringify(resolve('src/index.css'))};
      import ${JSON.stringify(resolve('src/App.css'))};
      const q = selector => document.querySelector(selector);
      const frame = () => new Promise(requestAnimationFrame);
      const until = async (predicate, stage) => {
        const deadline = performance.now() + 8000;
        while (!predicate()) {
          if (performance.now() > deadline) throw Error('Wizard did not reach ' + stage);
          await frame();
        }
      };
      const click = async element => { element.click(); await frame(); };
      let status = null;
      let discoveryReady = false;
      window.isTauri = true;
      window.__TAURI_INTERNALS__ = {transformCallback: () => 1, invoke: async command => {
        switch(command) {
          case 'plugin:event|listen': return 1;
          case 'plugin:event|unlisten': return;
          case 'library_transfer_network_status': return status;
          case 'library_transfer_interfaces': return [{id:'wifi',name:'Wi-Fi',addresses:['192.168.1.10'],automatic:true,index:1}];
          case 'document_uploads_list': return Array.from({length:187}, (_,i) => ({id:'book'+i,title:'Example book '+i,url:'/uploads/book'+i+'.html',format:'html',sourceKind:'html',textStatus:'ready',bytes:12,sections:1,importedAtMs:1}));
          case 'tts_list_saved_audiobooks': return [{id:'audio1',documentUrl:'/uploads/book1.html',title:'Example audiobook',audioDurationSec:600,wavBytes:123456}];
          case 'library_transfer_discovery_start': discoveryReady=false; return {id:9,state:'searching',name:null,peers:[]};
          case 'library_transfer_discovery_status': return discoveryReady ? {id:9,state:'finished',name:null,peers:[{id:'peer',name:'Papercut receiver 82',addresses:['192.168.1.20:53318']}]} : {id:9,state:'searching',name:null,peers:[]};
          case 'library_transfer_discovery_select': return '192.168.1.20:53318';
          case 'library_transfer_discovery_stop': return;
          case 'library_transfer_diagnostics': return {appVersion:'1.11.3',build:null,os:'linux',arch:'x86_64',protocol:'PCLAN004',events:[{attempt:1,role:'discovery',timestampMs:Date.now(),elapsedMs:123,phase:'discovery',level:'warning',code:'stopped',bytes:null,totalBytes:null,items:null,totalItems:null,port:null,addressScope:null,requiredBytes:null,availableBytes:null,imported:null,skipped:null,failed:null,ioKind:null,osCode:null}],dropped:0};
          case 'library_transfer_network_start':
            status={id:1,role:'sender',mode:'pull',state:'waiting',listenerReady:true,addresses:['192.168.1.10:53318'],code:'2345-ABCD-GHJK',expiresAtMs:Date.now()+600000,cancellable:true,canRetry:false,documents:1,audiobooks:0,packageBytes:100,bytesTransferred:0,receiverProgress:null,error:null,result:null};
            return status;
          default: throw Error(command);
        }
      }};
      const noOverflow = () => q('.app-dialog-body').scrollWidth <= q('.app-dialog-body').clientWidth + 1;
      const reachable = async element => {
        element.focus(); await frame();
        const r=element.getBoundingClientRect(), body=q('.app-dialog-body').getBoundingClientRect();
        return r.top >= body.top-1 && r.bottom <= body.bottom+1 && r.left >= body.left-1 && r.right <= body.right+1;
      };
      async function check() {
        const narrow = innerWidth === 320;
        await changeAppLocale(narrow ? 'ar' : 'en');
        document.documentElement.style.fontSize = narrow ? '24px' : '16px';
        createRoot(q('#root')).render(<LocaleProvider><LibraryTransferDialog onBack={()=>{}} onClose={()=>{}} onImported={()=>{}}/></LocaleProvider>);
        await until(() => q('.library-transfer-home button:not(:disabled)'), 'home');
        const destinations = [...document.querySelectorAll('.library-transfer-home button')];
        const methodHeadings = [...document.querySelectorAll('.library-transfer-home > h3')];
        const headingIcons = methodHeadings.length === 2 && methodHeadings.every(heading => {
          const icon = heading.querySelector('svg[aria-hidden="true"][focusable="false"]');
          const label = heading.querySelector('span');
          if (!icon || !label?.textContent.trim()) return false;
          const iconBounds = icon.getBoundingClientRect(), labelBounds = label.getBoundingClientRect();
          return iconBounds.width > 0 && (narrow ? iconBounds.left >= labelBounds.right : iconBounds.right <= labelBounds.left);
        });
        const home = noOverflow() && headingIcons && destinations.length === 4 && destinations.every(button =>
          button.classList.contains('app-dialog-cancel') && button.textContent.trim() &&
          button.querySelector('svg[aria-hidden="true"]') && button.querySelector('.chevron-icon[aria-hidden="true"]'));
        const direction = !narrow || new DOMMatrixReadOnly(getComputedStyle(destinations[0].querySelector('.chevron-icon')).transform).a === -1;
        destinations[1].focus();
        window.keyboardReady = true;
        await until(() => q('.library-transfer-network-row'), 'receive setup');
        await click(q('.library-transfer-network .library-transfer-disclosure-trigger'));
        const networkButton = q('.library-transfer-network-row .app-select-button');
        const refreshButton = q('.library-transfer-network-row > button');
        const port = q('.library-transfer-port input');
        const networkSettings = noOverflow() && Math.abs(networkButton.getBoundingClientRect().height - refreshButton.getBoundingClientRect().height) < 1 &&
          port.inputMode === 'numeric' && await reachable(port);
        await until(() => q('.library-transfer-copy-report:not(:disabled)'), 'receive diagnostics');
        await click(q('.library-transfer-diagnostics .library-transfer-disclosure-trigger'));
        const receiveDetails = noOverflow() && await reachable(q('.library-transfer-copy-report')) &&
          q('.library-transfer-diagnostic-event-header [data-level="warning"]')?.textContent === 'WARNING';
        const receiveBody = q('.app-dialog-body');
        receiveBody.scrollTop = receiveBody.scrollHeight;
        await frame();
        const receiveScrolled = receiveBody.scrollTop > 0;
        await click(q('.library-transfer-diagnostics .library-transfer-disclosure-trigger'));
        await click(q('.library-transfer-network .library-transfer-disclosure-trigger'));
        await frame();
        const receiveClamped = receiveBody.scrollTop <= Math.max(0,receiveBody.scrollHeight - receiveBody.clientHeight) + 1;
        receiveBody.scrollTop = 0;
        await frame();
        const receiveRecovered = receiveScrolled && receiveClamped && receiveBody.scrollTop === 0
          && q('.library-transfer-network h3').getBoundingClientRect().top >= receiveBody.getBoundingClientRect().top - 1;
        await click(q('.app-dialog-back'));
        await until(() => q('.library-transfer-home button:not(:disabled)'), 'return home');
        await click(q('.library-transfer-home button'));
        await until(() => q('.library-transfer-picker-list input'), 'content selection');
        const body = q('.app-dialog-body');
        const clearLayout = () => q('.library-transfer-picker-list').getBoundingClientRect().bottom <= q('.library-transfer-picker-footer').getBoundingClientRect().top + 1;
        await click(q('.library-transfer-picker-footer .library-transfer-secondary-action'));
        await until(() => q('.library-transfer-privacy-note'), 'empty file picker');
        const emptyFilePicker = clearLayout() && q('.library-transfer-primary').disabled
          && (narrow || q('.library-transfer-primary').getBoundingClientRect().bottom <= body.getBoundingClientRect().bottom + 1);
        await click(q('.library-transfer-picker-footer .library-transfer-secondary-action'));
        await until(() => q('.library-transfer-step'), 'empty nearby picker');
        await click(q('.library-transfer-picker-list input'));
        const list = q('.library-transfer-picker-list');
        const scrollArea = list.scrollHeight > list.clientHeight ? list : body;
        scrollArea.scrollTop = scrollArea.scrollHeight;
        await frame();
        const longListScrolled = scrollArea.scrollTop > 0;
        const tab = index => document.querySelectorAll('[role="tab"]')[index];
        const switchTab = async (index, key) => {
          const from = q('[role="tab"][aria-selected="true"]');
          from.focus();
          from.dispatchEvent(new KeyboardEvent('keydown', {key, bubbles:true,cancelable:true}));
          await until(() => tab(index).getAttribute('aria-selected') === 'true', 'category tab');
        };
        const persistentFooter = narrow || q('.library-transfer-primary').getBoundingClientRect().bottom <= body.getBoundingClientRect().bottom + 1;
        await switchTab(1, narrow ? 'ArrowLeft' : 'ArrowRight');
        await until(() => q('.library-transfer-picker-list input'), 'audio list');
        const audio = q('.library-transfer-picker-list input');
        await click(audio);
        await switchTab(0, narrow ? 'ArrowRight' : 'ArrowLeft');
        const rows = () => [...document.querySelectorAll('.library-transfer-picker-list input')];
        await until(() => rows().length === 187, 'document list');
        const recoveredScroll = await reachable(tab(0)) && await reachable(rows()[0]) && rows()[0].checked && rows()[1].checked && rows()[1].disabled;
        const setQuery = async value => {
          const input = q('.library-transfer-filter input');
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,value);
          input.dispatchEvent(new Event('input',{bubbles:true}));
          await frame();
        };
        await setQuery('no match at all');
        const emptySearch = rows().length === 0;
        await click(q('.library-transfer-filter button'));
        await until(() => rows().length === 187, 'cleared search');
        await setQuery('Example book 18');
        const scopedCount = rows().length;
        await click(q('.library-transfer-picker-master'));
        await click(q('.library-transfer-filter button'));
        const scopedSelection = rows()[0].checked && rows().filter(row=>row.checked).length === scopedCount + 2;
        await setQuery('Example book 18');
        const selectedOnly = () => q('.library-transfer-picker-toolbar label:last-child input');
        await click(selectedOnly());
        await click(q('.library-transfer-picker-clear'));
        const clearedScope = rows().length === 0 && document.activeElement === selectedOnly();
        await click(selectedOnly());
        await switchTab(1, narrow ? 'ArrowLeft' : 'ArrowRight');
        const audioRetained = q('.library-transfer-picker-list input').checked && q('.library-transfer-filter input').value === '';
        await switchTab(0, narrow ? 'ArrowRight' : 'ArrowLeft');
        const filterRetained = q('.library-transfer-filter input').value === 'Example book 18';
        await click(q('.library-transfer-filter button'));
        const preservedHidden = rows().filter(row=>row.checked).length === 2 && rows()[1].disabled;
        const countLabels = () => [...document.querySelectorAll('.library-transfer-selection-counts > span')];
        const selectionCounts = countLabels().length === 2 && countLabels().every(count =>
          count.textContent.trim() && count.querySelector('svg[aria-hidden="true"]')?.getBoundingClientRect().width > 0);
        const picker = longListScrolled && persistentFooter && recoveredScroll && emptySearch && scopedSelection
          && clearedScope && audioRetained && filterRetained && preservedHidden && selectionCounts;
        const dialogHeight = q('.library-transfer-dialog').getBoundingClientRect().height;
        await click(q('.library-transfer-picker-footer .library-transfer-secondary-action'));
        await until(() => q('.library-transfer-privacy-note'), 'file picker');
        const fileAction = q('.library-transfer-primary');
        const fileFit = narrow || fileAction.getBoundingClientRect().bottom <= body.getBoundingClientRect().bottom + 1;
        const filePicker = emptyFilePicker && clearLayout() && noOverflow() && Math.abs(q('.library-transfer-dialog').getBoundingClientRect().height - dialogHeight) < 1
          && fileFit && await reachable(fileAction) && await reachable(q('.library-transfer-picker-footer .library-transfer-secondary-action'))
          && rows()[0].checked && rows()[1].checked;
        await click(q('.library-transfer-picker-footer .library-transfer-secondary-action'));
        await until(() => q('.library-transfer-step'), 'nearby picker');
        const content = noOverflow() && Boolean(q('.library-transfer-step')) && await reachable(q('.library-transfer-primary'));
        await click(q('.library-transfer-primary'));
        await until(() => q('.library-transfer-nearby > button'), 'device discovery');
        const initialDevice = noOverflow() && countLabels().length === 2 && countLabels().every(count => count.querySelector('svg[aria-hidden="true"]'))
          && !q('[placeholder="ABCD-EFGH-JKLM"]') && q('.library-transfer-nearby > button').classList.contains('library-transfer-primary');
        await click(q('.library-transfer-nearby > .library-transfer-secondary-action'));
        await until(() => q('[placeholder="192.168.1.20:53318"]'), 'manual address');
        const manual = q('[placeholder="192.168.1.20:53318"]');
        const manualFocus = document.activeElement === manual && !q('.library-transfer-nearby')
          && q('[placeholder="ABCD-EFGH-JKLM"]') && await reachable(manual);
        await click(q('.library-transfer-secondary-actions button'));
        await until(() => q('.library-transfer-nearby > button'), 'nearby recovery');
        const device = initialDevice && manualFocus && !q('[placeholder="192.168.1.20:53318"]');
        await click(q('.library-transfer-nearby > button'));
        await until(() => q('.library-transfer-nearby-searching .spinner'), 'discovery spinner');
        const spinner = q('.library-transfer-nearby-searching .spinner');
        const searchSpinner = spinner.getAttribute('aria-hidden') === 'true' && spinner.getBoundingClientRect().width >= 12
          && !q('.library-transfer-nearby > button').classList.contains('library-transfer-primary');
        discoveryReady = true;
        await until(() => q('.library-transfer-nearby li button'), 'nearby results');
        await click(q('.library-transfer-nearby li button'));
        await until(() => q('[placeholder="ABCD-EFGH-JKLM"]'), 'code entry');
        const codeInput = q('[placeholder="ABCD-EFGH-JKLM"]');
        const code = noOverflow() && !q('.library-transfer-nearby') && document.activeElement === codeInput && await reachable(codeInput);
        const action = q('.library-transfer-network > .library-transfer-primary').getBoundingClientRect();
        const visibleAction = innerWidth !== 390 || action.bottom <= q('.app-dialog-body').getBoundingClientRect().bottom + 1;
        await click(q('.library-transfer-switch-pairing'));
        await until(() => q('.library-transfer-port input'), 'show-code method');
        const listener = noOverflow() && !q('[placeholder="ABCD-EFGH-JKLM"]') && await reachable(q('.library-transfer-network > .library-transfer-primary'));
        await click(q('.library-transfer-network > .library-transfer-primary'));
        await until(() => q('.library-transfer-code code'), 'waiting code');
        const cancel = q('.library-transfer-cancel');
        const distinctCancel = cancel && !cancel.disabled && cancel.classList.contains('app-dialog-submit-danger')
          && cancel.getBoundingClientRect().width < body.clientWidth && await reachable(cancel);
        const waiting = noOverflow() && distinctCancel && q('.library-transfer-code code').textContent === '2345-ABCD-GHJK'
          && q('.library-transfer-code').getAttribute('role') === 'status' && Boolean(q('.library-transfer-info-note[role="note"] svg[aria-hidden="true"]'));
        await until(() => q('.library-transfer-copy-report:not(:disabled)'), 'diagnostics');
        await click(q('.library-transfer-diagnostics .library-transfer-disclosure-trigger'));
        const summary=q('.library-transfer-diagnostics .library-transfer-disclosure-trigger').getBoundingClientRect();
        const copy=q('.library-transfer-copy-report').getBoundingClientRect();
        const diagnostics = noOverflow() && copy.top >= summary.bottom - 1 && await reachable(q('.library-transfer-copy-report'));
        await click(q('.library-transfer-session .library-transfer-disclosure-trigger'));
        body.scrollTop = body.scrollHeight;
        await frame();
        const waitingScrolled = body.scrollTop > 0;
        await click(q('.library-transfer-diagnostics .library-transfer-disclosure-trigger'));
        await click(q('.library-transfer-session .library-transfer-disclosure-trigger'));
        await frame();
        const waitingClamped = body.scrollTop <= Math.max(0,body.scrollHeight - body.clientHeight) + 1;
        body.scrollTop = 0;
        await frame();
        const waitingRecovered = waitingScrolled && waitingClamped && body.scrollTop === 0
          && q('.library-transfer-guided h3').getBoundingClientRect().top >= body.getBoundingClientRect().top - 1;
        status = {...status, state:'complete', listenerReady:false, canRetry:false, cancellable:false, documents:2, audiobooks:0};
        await until(() => q('.library-transfer-completion h3'), 'sender completion');
        const sent = q('.library-transfer-sent-counts');
        const completion = noOverflow() && q('.library-transfer-completion').getAttribute('role') === 'status'
          && sent.childElementCount === 1 && sent.querySelector('svg[aria-hidden="true"]').getBoundingClientRect().width > 0
          && await reachable(q('.library-transfer-result-actions button'));
        parent.postMessage({type:'capture-result',result:{home,direction,networkSettings,receiveDetails,receiveRecovered,picker,filePicker,content,device,searchSpinner,code,visibleAction,listener,waiting,diagnostics,waitingRecovered,completion}}, '*');
      }
      check().catch(error=>parent.postMessage({type:'capture-result',result:{error:String(error)}}, '*'));
    `)
    await build({
      root: directory,
      publicDir: false,
      configFile: false,
      logLevel: 'silent',
      base: './',
      resolve: { alias: { 'react/jsx-runtime': resolve('node_modules/react/jsx-runtime.js') } },
      esbuild: {
        jsx: 'automatic',
        jsxDev: false,
      },
    })
    for (const width of [320, 390, 900]) {
      const result = await runBrowserFixture(join(directory, String(width)), join(directory, 'dist/index.html'), width, undefined, undefined, ['Enter'])
      expect(result, `${width}px`).toEqual({
        home: true,
        direction: true,
        networkSettings: true,
        receiveDetails: true,
        receiveRecovered: true,
        picker: true,
        filePicker: true,
        content: true,
        device: true,
        searchSpinner: true,
        code: true,
        visibleAction: true,
        listener: true,
        waiting: true,
        diagnostics: true,
        waitingRecovered: true,
        completion: true,
      })
    }
  } finally {
    rmSync(directory, {
      recursive: true,
      force: true,
    })
  }
}, 30_000)
