import {
  useEffect,
  useEffectEvent,
  useId,
  useRef,
  type FormEvent,
  type ReactNode,
  type RefObject,
} from 'react'
import { useTranslation } from 'react-i18next'
import './AppDialog.css'

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'button:not([disabled])',
  'textarea:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'summary',
  '[tabindex]:not([tabindex="-1"])',
].join(',')

interface AppDialogProps {
  title: ReactNode
  description?: ReactNode
  children?: ReactNode
  actions?: ReactNode
  className?: string
  showCloseButton?: boolean
  navigationDisabled?: boolean
  fallbackFocusRef?: RefObject<HTMLElement | null>
  onBack?: () => void
  onCancel: () => void
  onSubmit?: (event: FormEvent) => void
}

export function AppDialogBackButton({ disabled, onBack }: { disabled?: boolean;
  onBack: () => void }) {
  const { t } = useTranslation()
  return (
    <button type="button" className="app-dialog-cancel app-dialog-back" disabled={disabled}
      aria-label={t('common.back')} title={t('common.back')} onClick={onBack}>
      <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m12 5-7 7 7 7M5 12h14" /></svg>
    </button>
  )
}

export function AppDialog({ title, description, children, actions, className, showCloseButton = false, navigationDisabled = false, fallbackFocusRef, onBack, onCancel, onSubmit }: AppDialogProps) {
  const { t } = useTranslation()
  const titleId = useId()
  const descriptionId = useId()
  const dialogRef = useRef<HTMLDivElement | HTMLFormElement | null>(null)
  // Capture the opener before a child autofocus or layout effect can move focus.
  const openerRef = useRef<HTMLElement | null>(typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
    ? document.activeElement : null)
  // Use one busy guard for Close, Escape and backdrop dismissal, including updated transfer state.
  const dismiss = () => {
    if (!navigationDisabled) {
      onCancel()
    }
  }
  const cancelDialog = useEffectEvent(dismiss)
  const restoreDialogFocus = useEffectEvent((previousFocus: HTMLElement | null) => {
    const focusTarget = previousFocus?.isConnected ? previousFocus : fallbackFocusRef?.current
    if (focusTarget?.isConnected) {
      focusTarget.focus()
    }
  })
  const dialogClassName = 'app-dialog' + (showCloseButton || onBack ? ' app-dialog-navigable' : '') + (className ? ` ${className}` : '')
  const setDialogRef = (node: HTMLDivElement | HTMLFormElement | null) => {
    dialogRef.current = node
  }

  useEffect(() => {
    const dialog = dialogRef.current
    if (!dialog) {
      return
    }
    const dialogElement = dialog
    // A previous dialog may restore the original opener as this one takes its place.
    const active = document.activeElement
    const previousFocus = active instanceof HTMLElement && !dialogElement.contains(active)
      ? active : openerRef.current

    function handleKeyDown(event: KeyboardEvent) {
      // WebKitGTK reports Shift+Tab as Unidentified while its physical code remains Tab.
      const tab = event.key === 'Tab' || (event.key === 'Unidentified' && event.code === 'Tab')
      if (event.key !== 'Escape' && !tab) {
        return
      }
      // Let an open select, editor, or newer modal consume its own keyboard events first.
      const modals = document.querySelectorAll('.app-dialog[aria-modal="true"]')
      if (event.defaultPrevented || event.isComposing || modals[modals.length - 1] !== dialogElement) {
        return
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        cancelDialog()
        return
      }

      const focusable = getFocusableElements(dialogElement)
      if (focusable.length === 0) {
        event.preventDefault()
        dialogElement.focus()
        return
      }

      const first = focusable[0]
      const last = focusable[focusable.length - 1]
      const active = document.activeElement
      const activeInside = active instanceof Node && dialogElement.contains(active)
      if (!activeInside || active === dialogElement) {
        event.preventDefault()
        ;(event.shiftKey ? last : first).focus()
      } else if (event.shiftKey && (active === first || Boolean(active && (active.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING)))) {
        event.preventDefault()
        last.focus()
      } else if (!event.shiftKey && (active === last || Boolean(active && (active.compareDocumentPosition(last) & Node.DOCUMENT_POSITION_PRECEDING)))) {
        event.preventDefault()
        first.focus()
      }
    }

    // A WebView can retain an offset from a larger dialog after its content shrinks.
    let scrollFrame: number | undefined
    const scheduleScrollClamp = () => {
      if (scrollFrame !== undefined) {
        return
      }
      scrollFrame = requestAnimationFrame(() => {
        scrollFrame = undefined
        const body = dialogElement.querySelector<HTMLElement>('.app-dialog-body')
        for (const scroller of [dialogElement, body]) {
          if (scroller && scroller.scrollTop !== 0) {
            const maximum = Math.max(0, scroller.scrollHeight - scroller.clientHeight)
            if (scroller.scrollTop > maximum || scroller.scrollTop < 0) {
              scroller.scrollTop = Math.min(Math.max(0, scroller.scrollTop), maximum)
            }
          }
        }
      })
    }
    const contentObserver = new MutationObserver(scheduleScrollClamp)
    contentObserver.observe(dialogElement, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: ['open', 'hidden', 'class', 'style', 'aria-expanded'],
    })
    const resizeObserver = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(scheduleScrollClamp)
    resizeObserver?.observe(dialogElement)
    const body = dialogElement.querySelector('.app-dialog-body')
    if (body) {
      resizeObserver?.observe(body)
    }
    // WebKit can focus an input beyond a modal's visible scroll area without revealing it.
    let focusFrame: number | undefined
    function revealFocusedControl(target: EventTarget | null) {
      if (!(target instanceof HTMLElement) || !dialogElement.contains(target)) {
        return
      }
      if (focusFrame !== undefined) {
        cancelAnimationFrame(focusFrame)
      }
      focusFrame = requestAnimationFrame(() => {
        focusFrame = undefined
        if (document.activeElement !== target || !dialogElement.contains(target)) {
          return
        }
        for (let scroller = target.parentElement; scroller && dialogElement.contains(scroller); scroller = scroller.parentElement) {
          if (scroller.scrollHeight <= scroller.clientHeight || !/^(auto|scroll)$/.test(getComputedStyle(scroller).overflowY)) {
            continue
          }
          const top = scroller.getBoundingClientRect().top + scroller.clientTop
          const bottom = top + scroller.clientHeight
          const bounds = target.getBoundingClientRect()
          if (bounds.top < top) {
            scroller.scrollTop += bounds.top - top
          } else if (bounds.bottom > bottom) {
            scroller.scrollTop += bounds.bottom - bottom
          }
        }
      })
    }

    const handleFocusIn = (event: Event) => revealFocusedControl(event.target)
    const handleViewportResize = () => {
      scheduleScrollClamp()
      revealFocusedControl(document.activeElement)
    }

    document.addEventListener('keydown', handleKeyDown)
    dialogElement.addEventListener('focusin', handleFocusIn)
    window.visualViewport?.addEventListener('resize', handleViewportResize)
    if (!dialogElement.contains(document.activeElement)) {
      const firstFocusable = getFocusableElements(dialogElement)[0]
      ;(firstFocusable ?? dialogElement).focus()
    }
    revealFocusedControl(document.activeElement)
    return () => {
      document.removeEventListener('keydown', handleKeyDown)
      dialogElement.removeEventListener('focusin', handleFocusIn)
      window.visualViewport?.removeEventListener('resize', handleViewportResize)
      resizeObserver?.disconnect()
      contentObserver.disconnect()
      if (scrollFrame !== undefined) {
        cancelAnimationFrame(scrollFrame)
      }
      if (focusFrame !== undefined) {
        cancelAnimationFrame(focusFrame)
      }
      const focusedDialog = document.activeElement?.closest('.app-dialog[aria-modal="true"]')
      // A replacement dialog can focus its heading before this cleanup runs.
      if (!focusedDialog || focusedDialog === dialogElement) {
        restoreDialogFocus(previousFocus)
      }
    }
  }, [])

  const content = (
    <>
      <header className="app-dialog-header">
        {(onBack || showCloseButton) && <div className="app-dialog-navigation">
          {onBack && <AppDialogBackButton disabled={navigationDisabled} onBack={onBack} />}
          {showCloseButton && <button type="button" className="app-dialog-cancel app-dialog-close"
            disabled={navigationDisabled} aria-label={t('common.close')} title={t('common.close')} onClick={dismiss}>
            <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="m6 6 12 12M6 18 18 6" /></svg>
          </button>}
        </div>}
        <h2 id={titleId}>{title}</h2>
        {description && <p id={descriptionId}>{description}</p>}
      </header>
      {children && <div className="app-dialog-body">{children}</div>}
      {actions && <div className="app-dialog-actions">{actions}</div>}
    </>
  )

  return (
    <div className="app-dialog-backdrop" role="presentation" onClick={dismiss}>
      {onSubmit ? (
        <form
          ref={setDialogRef}
          className={dialogClassName}
          role="dialog"
          aria-modal="true"
          aria-labelledby={titleId}
          aria-describedby={description ? descriptionId : undefined}
          tabIndex={-1}
          onClick={(event) => event.stopPropagation()}
          onSubmit={onSubmit}
        >
          {content}
        </form>
      ) : (
        <div
          ref={setDialogRef}
          className={dialogClassName}
          role="dialog"
          aria-modal="true"
          aria-labelledby={titleId}
          aria-describedby={description ? descriptionId : undefined}
          tabIndex={-1}
          onClick={(event) => event.stopPropagation()}
        >
          {content}
        </div>
      )}
    </div>
  )
}

function getFocusableElements(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR))
    .filter((element) => !element.matches(':disabled') && !element.closest('[hidden], [inert], details:not([open]) > :not(summary)')
      && (!element.hasAttribute('tabindex') || element.tabIndex >= 0)
      && element.getClientRects().length > 0 && getComputedStyle(element).visibility !== 'hidden')
}
