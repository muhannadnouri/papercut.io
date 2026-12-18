import { invoke } from '@tauri-apps/api/core'
import {
  useEffect,
  useState,
} from 'react'

interface MynaModelStatus {
  installed: boolean
  hasFiles: boolean
  downloadBytes: number
}

export function useMynaModel(enabled: boolean) {
  const [status, setStatus] = useState<MynaModelStatus>()
  const [busy, setBusy] = useState<'install' | 'remove'>()
  const [stopping, setStopping] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!enabled) {
      return
    }
    let alive = true
    invoke<MynaModelStatus>('myna_ocr_status').then(result => {
      if (alive) {
        setStatus(result)
      }
    }).catch(() => {
      if (alive) {
        setStatus(undefined)
      }
    })
    return () => {
      alive = false
    }
  }, [enabled])

  async function mutate(action: 'install' | 'remove') {
    setError('')
    setBusy(action)
    try {
      await invoke('myna_ocr_' + action)
    } catch (failure) {
      if (!String(failure).includes('Myna download cancelled')) {
        setError(String(failure))
      }
    } finally {
      try {
        setStatus(await invoke<MynaModelStatus>('myna_ocr_status'))
      } catch {
        setStatus(undefined)
      }
      setBusy(undefined)
      setStopping(false)
    }
  }

  async function cancel() {
    setStopping(true)
    try {
      await invoke('myna_ocr_cancel_install')
    } catch (failure) {
      setError(String(failure))
      setStopping(false)
    }
  }

  return {
    status,
    busy,
    stopping,
    error,
    mutate,
    cancel,
  }
}
