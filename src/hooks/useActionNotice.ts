import { useCallback, useEffect, useRef, useState } from 'react'

export interface ActionNoticeState {
  status: 'success' | 'cancelled' | 'error'
  message: string
}

const NOTICE_TIMEOUT_MS = 10000

export function useActionNotice() {
  const [noticeState, setNoticeState] = useState<ActionNoticeState | null>(null)
  const timer = useRef<number | null>(null)

  const clearTimer = useCallback(() => {
    if (timer.current === null) return
    window.clearTimeout(timer.current)
    timer.current = null
  }, [])

  const dismissNotice = useCallback(() => {
    clearTimer()
    setNoticeState(null)
  }, [clearTimer])

  const showNotice = useCallback((notice: ActionNoticeState) => {
    clearTimer()
    setNoticeState(notice)
    timer.current = window.setTimeout(dismissNotice, NOTICE_TIMEOUT_MS)
  }, [clearTimer, dismissNotice])

  useEffect(() => clearTimer, [clearTimer])

  return { noticeState, dismissNotice, showNotice }
}
