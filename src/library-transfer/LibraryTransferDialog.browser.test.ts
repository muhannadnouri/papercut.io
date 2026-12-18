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
      import {changeAppLocale} from ${JSON.stringify(resolve('src/i18n/index.ts'))};
      import ${JSON.stringify(resolve('src/index.css'))};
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
      window.isTauri = true;
      window.__TAURI_INTERNALS__ = {transformCallback: () => 1, invoke: async command => {
        switch(command) {
          case 'plugin:event|listen': return 1;
          case 'plugin:event|unlisten': return;
          case 'library_transfer_network_status': return status;
          case 'library_transfer_interfaces': return [{id:'wifi',name:'Wi-Fi',addresses:['192.168.1.10'],automatic:true,index:1}];
          case 'document_uploads_list': return [{id:'book',title:'Example book',url:'/uploads/book.html',format:'html',sourceKind:'html',textStatus:'ready',bytes:12,sections:1,importedAtMs:1}];
          case 'tts_list_saved_audiobooks': return [];
          case 'library_transfer_discovery_start': return {id:9,state:'finished',name:null,peers:[{id:'peer',name:'Papercut receiver 82',addresses:['192.168.1.20:53318']}]};
          case 'library_transfer_discovery_select': return '192.168.1.20:53318';
          case 'library_transfer_discovery_stop': return;
          case 'library_transfer_diagnostics': return {appVersion:'1.11.3',build:null,os:'linux',arch:'x86_64',protocol:'PCLAN004',events:[],dropped:0};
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
        createRoot(q('#root')).render(<LibraryTransferDialog onBack={()=>{}} onClose={()=>{}} onImported={()=>{}}/>);
        await until(() => q('.library-transfer-home button:not(:disabled)'), 'home');
        const destinations = [...document.querySelectorAll('.library-transfer-home button')];
        const home = noOverflow() && destinations.length === 4 && destinations.every(button =>
          button.classList.contains('app-dialog-cancel') && button.textContent.trim() &&
          button.querySelector('svg[aria-hidden="true"]') && button.querySelector('.chevron-icon[aria-hidden="true"]'));
        const direction = !narrow || new DOMMatrixReadOnly(getComputedStyle(destinations[0].querySelector('.chevron-icon')).transform).a === -1;
        q('.library-transfer-home button').focus();
        window.keyboardReady = true;
        await until(() => q('.library-transfer-picker-list input'), 'content selection');
        await click(q('.library-transfer-picker-list input'));
        const content = noOverflow() && Boolean(q('.library-transfer-step')) && await reachable(q('.library-transfer-primary'));
        await click(q('.library-transfer-primary'));
        await until(() => q('.library-transfer-nearby > button'), 'device discovery');
        const device = noOverflow() && !q('[placeholder="ABCD-EFGH-JKLM"]') && q('.library-transfer-nearby > button').classList.contains('library-transfer-primary');
        await click(q('.library-transfer-nearby > button'));
        await until(() => q('.library-transfer-nearby li button'), 'nearby results');
        await click(q('.library-transfer-nearby li button'));
        await until(() => q('[placeholder="ABCD-EFGH-JKLM"]'), 'code entry');
        const codeInput = q('[placeholder="ABCD-EFGH-JKLM"]');
        const code = noOverflow() && !q('.library-transfer-nearby') && document.activeElement === codeInput && await reachable(codeInput);
        const action = q('.library-transfer-network > .library-transfer-primary').getBoundingClientRect();
        const visibleAction = innerWidth !== 390 || action.bottom <= q('.app-dialog-body').getBoundingClientRect().bottom + 1;
        await click(q('.library-transfer-mode button'));
        await until(() => q('.library-transfer-mode button[aria-pressed="true"]') === q('.library-transfer-mode button'), 'show-code method');
        const listener = noOverflow() && !q('[placeholder="ABCD-EFGH-JKLM"]') && await reachable(q('.library-transfer-network > .library-transfer-primary'));
        await click(q('.library-transfer-network > .library-transfer-primary'));
        await until(() => q('.library-transfer-code code'), 'waiting code');
        const waiting = noOverflow() && q('.library-transfer-code code').textContent === '2345-ABCD-GHJK' && q('.library-transfer-code').getAttribute('role') === 'status';
        await until(() => q('.library-transfer-copy-report:not(:disabled)'), 'diagnostics');
        await click(q('.library-transfer-diagnostics summary'));
        const summary=q('.library-transfer-diagnostics summary').getBoundingClientRect();
        const copy=q('.library-transfer-copy-report').getBoundingClientRect();
        const diagnostics = noOverflow() && copy.top >= summary.bottom - 1 && await reachable(q('.library-transfer-copy-report'));
        parent.postMessage({type:'capture-result',result:{home,direction,content,device,code,visibleAction,listener,waiting,diagnostics}}, '*');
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
        content: true,
        device: true,
        code: true,
        visibleAction: true,
        listener: true,
        waiting: true,
        diagnostics: true,
      })
    }
  } finally {
    rmSync(directory, {
      recursive: true,
      force: true,
    })
  }
}, 30_000)
