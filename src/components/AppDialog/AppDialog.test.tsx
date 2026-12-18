// @vitest-environment jsdom
import {
  act,
  StrictMode,
  type FormEvent,
  type ReactNode,
} from 'react'
import {
  createRoot,
  type Root,
} from 'react-dom/client'
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { AppDialog } from './AppDialog'

vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }))

let root: Root
let container: HTMLDivElement
let opener: HTMLButtonElement

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  document.body.innerHTML = '<button>Open Settings</button><div id="mount"></div>'
  opener = document.querySelector('button')!
  opener.focus()
  container = document.querySelector('#mount')!
  root = createRoot(container)
  // jsdom has no layout; give visible fixtures rectangles without replacing DOM focus/events.
  vi.spyOn(HTMLElement.prototype, 'getClientRects').mockImplementation(function (this: HTMLElement) {
    return (this.closest('[hidden]') || this.style.display === 'none'
      ? [] : [new DOMRect(0, 0, 44, 44)]) as unknown as DOMRectList
  })
})

afterEach(async () => {
  await act(() => root.unmount())
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  document.body.replaceChildren()
})

async function render(content: ReactNode) {
  await act(() => root.render(content))
}
async function click(selector: string) {
  await act(() => container.querySelector<HTMLElement>(selector)!.click())
}
async function key(key: string, shiftKey = false) {
  const event = new KeyboardEvent('keydown', {
    key,
    shiftKey,
    bubbles: true,
    cancelable: true,
  })
  await act(() => document.activeElement!.dispatchEvent(event))
  return event
}

it.each([false, true])('clamps a stale modal scroll offset after content shrinks (navigable=%s)', async navigable => {
  await render(<AppDialog title="Details" onCancel={vi.fn()} showCloseButton={navigable}>
    <details open><summary>Advanced</summary><p>Expanded content</p></details>
  </AppDialog>)
  const scroller = container.querySelector<HTMLElement>(navigable ? '.app-dialog-body' : '.app-dialog')!
  let scrollHeight = 600
  Object.defineProperties(scroller, {
    scrollHeight: {
      configurable: true,
      get: () => scrollHeight,
    },
    clientHeight: {
      configurable: true,
      value: 200,
    },
  })
  scroller.scrollTop = 350
  await act(async () => {
    scrollHeight = 250
    container.querySelector('details')!.open = false
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
  })
  expect(scroller.scrollTop).toBe(50)
  await act(async () => {
    scrollHeight = 160
    container.querySelector('details')!.remove()
    await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))
  })
  expect(scroller.scrollTop).toBe(0)
})

it('repairs stale offsets when the modal viewport changes without a DOM mutation', async () => {
  let resize!: () => void
  const disconnect = vi.fn()
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) {
      resize = callback
    }
    observe() {}
    disconnect = disconnect
  })
  await render(<AppDialog title="Resize" showCloseButton onCancel={vi.fn()}><p>Content</p></AppDialog>)
  const body = container.querySelector<HTMLElement>('.app-dialog-body')!
  Object.defineProperties(body, {
    scrollHeight: {
      configurable: true,
      value: 120,
    },
    clientHeight: {
      configurable: true,
      value: 200,
    },
  })
  body.scrollTop = 90
  await act(async () => {
    resize()
    await new Promise<void>(resolve => requestAnimationFrame(() => resolve()))
  })
  expect(body.scrollTop).toBe(0)
  await render(null)
  expect(disconnect).toHaveBeenCalledOnce()
})

it.each([false, true])('reveals a focused control in both scroll areas (autofocus=%s)', async autofocus => {
  await render(<AppDialog title="Long list" showCloseButton onCancel={vi.fn()}>
    <div id="list" style={{ overflowY: 'auto' }}><button id="target" autoFocus={autofocus}>Item</button></div>
  </AppDialog>)
  const body = container.querySelector<HTMLElement>('.app-dialog-body')!
  body.style.overflowY = 'auto'
  const list = container.querySelector<HTMLElement>('#list')!
  const target = container.querySelector<HTMLElement>('#target')!
  Object.defineProperties(body, {
    scrollHeight: { value: 340 },
    clientHeight: { value: 100 },
  })
  Object.defineProperties(list, {
    scrollHeight: { value: 400 },
    clientHeight: { value: 80 },
  })
  vi.spyOn(body, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 200, 100))
  vi.spyOn(list, 'getBoundingClientRect').mockImplementation(() => new DOMRect(0, 200 - body.scrollTop, 200, 80))
  vi.spyOn(target, 'getBoundingClientRect').mockImplementation(() => new DOMRect(0, 450 - body.scrollTop - list.scrollTop, 200, 20))
  await act(async () => {
    if (!autofocus) {
      target.focus()
    }
    await new Promise<void>(resolve => requestAnimationFrame(() => resolve()))
  })
  expect(list.scrollTop).toBe(190)
  expect(body.scrollTop).toBe(180)
  expect(target.getBoundingClientRect().bottom).toBe(100)
})

it('lets a child consume Escape before dismissing the modal and only dismisses the top modal', async () => {
  const close = vi.fn()
  const topClose = vi.fn()
  await render(<>
    <AppDialog title="Settings" onCancel={close}><button>Underlying</button></AppDialog>
    <AppDialog title="Network" onCancel={topClose}>
      <button id="custom-select" onKeyDown={event => event.preventDefault()}>Open popover</button>
      <button id="ordinary">Closeable</button>
    </AppDialog>
  </>)
  container.querySelector<HTMLElement>('#custom-select')!.focus()
  await key('Escape')
  expect(topClose).not.toHaveBeenCalled()
  expect(close).not.toHaveBeenCalled()
  container.querySelector<HTMLElement>('#ordinary')!.focus()
  await key('Escape')
  expect(topClose).toHaveBeenCalledOnce()
  expect(close).not.toHaveBeenCalled()
})

it('keeps Back separate from Close and ignores clicks inside the dialog', async () => {
  const back = vi.fn()
  const close = vi.fn()
  await render(<AppDialog title="Settings" onBack={back} showCloseButton onCancel={close}>
    <input aria-label="Name" />
  </AppDialog>)
  expect(document.activeElement).toBe(container.querySelector('[aria-label="common.back"]'))
  await click('input')
  expect(close).not.toHaveBeenCalled()
  await click('[aria-label="common.back"]')
  expect(back).toHaveBeenCalledOnce()
  expect(close).not.toHaveBeenCalled()
  await click('[aria-label="common.close"]')
  expect(close).toHaveBeenCalledOnce()
  await click('.app-dialog-backdrop')
  expect(close).toHaveBeenCalledTimes(2)
})

it('uses the latest busy guard and Close handler for Escape, buttons and backdrop after rerender', async () => {
  const back = vi.fn()
  const oldClose = vi.fn()
  const close = vi.fn()
  const dialog = (busy: boolean, cancel: () => void) => <AppDialog title="Transfer"
    onBack={back} showCloseButton onCancel={cancel} navigationDisabled={busy}>
    <input aria-label="Transfer Code" />
  </AppDialog>
  await render(dialog(false, oldClose))
  await render(dialog(true, close))
  expect((await key('Escape')).defaultPrevented).toBe(true)
  await click('[aria-label="common.back"]')
  await click('[aria-label="common.close"]')
  await click('.app-dialog-backdrop')
  expect(back).not.toHaveBeenCalled()
  expect(oldClose).not.toHaveBeenCalled()
  expect(close).not.toHaveBeenCalled()
  await render(dialog(false, close))
  await key('Escape')
  await click('[aria-label="common.close"]')
  await click('.app-dialog-backdrop')
  await click('[aria-label="common.back"]')
  expect(close).toHaveBeenCalledTimes(3)
  expect(back).toHaveBeenCalledOnce()
  expect(oldClose).not.toHaveBeenCalled()
})

it('traps Tab in both directions, skips hidden/disabled controls and restores the opener', async () => {
  await render(<StrictMode><AppDialog title="Settings" onCancel={vi.fn()} showCloseButton>
    <button disabled>Unavailable</button><div hidden><button>Hidden</button></div>
    <input aria-label="Name" /><button>First action</button>
    <details><summary id="last">Show Details</summary><button>Copy</button><ol tabIndex={0}><li>Event</li></ol></details>
    <button tabIndex={-1}>Programmatic only</button><div inert><button>Inert</button></div>
    <button style={{ visibility: 'hidden' }}>Invisible</button>
  </AppDialog></StrictMode>)
  const first = container.querySelector<HTMLElement>('.app-dialog-close')!
  const last = container.querySelector<HTMLElement>('#last')!
  expect(document.activeElement).toBe(first)
  expect((await key('Tab', true)).defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(last)
  expect((await key('Tab')).defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(first)
  const webkitTab = new KeyboardEvent('keydown', {
    key: 'Unidentified',
    code: 'Tab',
    shiftKey: true,
    bubbles: true,
    cancelable: true,
  })
  await act(() => first.dispatchEvent(webkitTab))
  expect(webkitTab.defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(last)
  opener.focus()
  await key('Tab')
  expect(document.activeElement).toBe(first)
  opener.focus()
  await key('Tab', true)
  expect(document.activeElement).toBe(last)
  await render(null)
  expect(document.activeElement).toBe(opener)
})

it('focuses an actionless dialog and removes Escape listeners when unmounted', async () => {
  const close = vi.fn()
  await render(<StrictMode><AppDialog title="Working" onCancel={close} /></StrictMode>)
  const dialog = container.querySelector('[role="dialog"]')
  expect(document.activeElement).toBe(dialog)
  expect((await key('Tab')).defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(dialog)
  await key('Escape')
  expect(close).toHaveBeenCalledOnce()
  await render(null)
  expect(document.activeElement).toBe(opener)
  expect((await key('Escape')).defaultPrevented).toBe(false)
  expect(close).toHaveBeenCalledOnce()
})

it('restores the opener even when an input takes focus during the initial commit', async () => {
  await render(<AppDialog title="Edit" onCancel={vi.fn()}><input autoFocus aria-label="Name" /></AppDialog>)
  expect(document.activeElement).toBe(container.querySelector('input'))
  await render(null)
  expect(document.activeElement).toBe(opener)
})

it('keeps header navigation non-submitting while Save submits the form and Cancel dismisses it', async () => {
  const close = vi.fn()
  const back = vi.fn()
  const submit = vi.fn((event: FormEvent) => event.preventDefault())
  await render(<AppDialog title="Edit" onCancel={close} onSubmit={submit} onBack={back} showCloseButton
    actions={<><button type="button" onClick={close}>Cancel</button><button type="submit">Save</button></>}>
    <input aria-label="Name" />
  </AppDialog>)
  await click('input')
  await click('.app-dialog-back')
  expect(back).toHaveBeenCalledOnce()
  await click('.app-dialog-close')
  expect(close).toHaveBeenCalledOnce()
  expect(submit).not.toHaveBeenCalled()
  await click('[type="submit"]')
  expect(submit).toHaveBeenCalledOnce()
  expect(close).toHaveBeenCalledOnce()
  await click('.app-dialog-actions [type="button"]')
  expect(close).toHaveBeenCalledTimes(2)
})

it('wraps keyboard focus from a step heading before or after the remaining enabled controls', async () => {
  await render(<AppDialog title="Transfer" onBack={vi.fn()} showCloseButton navigationDisabled onCancel={vi.fn()}>
    <h3 id="before" tabIndex={-1}>Preparing</h3>
    <button disabled tabIndex={0}>Unavailable</button>
    <button id="cancel">Cancel transfer</button>
    <h3 id="after" tabIndex={-1}>Details</h3>
  </AppDialog>)
  container.querySelector<HTMLElement>('#before')!.focus()
  expect((await key('Tab', true)).defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(container.querySelector('#cancel'))
  container.querySelector<HTMLElement>('#after')!.focus()
  expect((await key('Tab')).defaultPrevented).toBe(true)
  expect(document.activeElement).toBe(container.querySelector('#cancel'))
})
