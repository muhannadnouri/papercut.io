import {
  Channel,
  invoke,
} from '@tauri-apps/api/core'
import {
  useEffect,
  useRef,
  useState,
} from 'react'

interface MynaModelStatus {
  installed: boolean
  hasFiles: boolean
  downloadBytes: number
  downloadPending: boolean
}

interface MynaProgress {
  status: 'downloading' | 'verifying'
  downloadedBytes: number
  totalBytes: number
  percent: number
}

function checkStatus() {
  return invoke<MynaModelStatus>('myna_ocr_status').catch(() => null)
}

export function useMynaModel(enabled: boolean) {
  // Undefined while checking, null after a failed check. An absent model has installed=false.
  const [status, setStatus] = useState<MynaModelStatus | null>()
  const [busy, setBusy] = useState<'install' | 'remove'>()
  const download = useRef<{ id: number;
    ready: boolean;
    pending: boolean } | null>(null)
  const [stopping, setStopping] = useState(false)
  const [error, setError] = useState('')
  const [progress, setProgress] = useState<MynaProgress | null>(null)

  useEffect(() => {
    if (!enabled) {
      return
    }
    let alive = true
    checkStatus().then(result => {
      if (alive) {
        setStatus(result)
      }
    })
    return () => {
      alive = false
    }
  }, [enabled])

  async function refresh() {
    setStatus(undefined)
    setStatus(await checkStatus())
  }

  async function mutate(action: 'install' | 'remove') {
    setError('')
    setBusy(action)
    try {
      if (action === 'install') {
        const channel = new Channel<MynaProgress>()
        const job = {
          id: channel.id,
          ready: false,
          pending: false,
        }
        download.current = job
        channel.onmessage = value => {
          if (download.current !== job) {
            return
          }
          job.ready = true
          setProgress(value)
          if (job.pending) {
            job.pending = false
            void cancel()
          }
        }
        await invoke('myna_ocr_install', { progress: channel })
      } else {
        await invoke('myna_ocr_remove')
      }
    } catch (failure) {
      if (!String(failure).includes('Myna download cancelled')) {
        setError(String(failure))
      }
    } finally {
      download.current = null
      await refresh()
      setProgress(null)
      setBusy(undefined)
      setStopping(false)
    }
  }

  async function cancel() {
    const job = download.current
    if (!job) {
      return
    }
    setStopping(true)
    if (!job.ready) {
      job.pending = true
      return
    }
    try {
      await invoke('myna_ocr_cancel_install', { channelId: job.id })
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
    progress: progress && {
      ...progress,
      message: '',
    },
    refresh,
    mutate,
    cancel,
  }
}
