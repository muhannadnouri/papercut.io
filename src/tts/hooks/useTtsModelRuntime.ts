import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import i18n from '../../i18n'
import {
  getNativeTtsCapabilities,
  getNativeTtsModelStatus,
  installNativeTtsModel,
  listenNativeTtsModelInstallProgress,
  probeNativeSilmaSidecar,
  removeNativeTtsModel,
  type NativeTtsCapabilities,
  type NativeTtsModelInstallProgress,
  type NativeTtsModelStatus,
} from '../api/nativeTts'
import { logTtsDiagnostic } from '../diagnostics/TtsDiagnostics'
import { FALLBACK_TTS_MODELS } from '../models'
import {
  nativeTtsErrorDetail,
  nativeTtsErrorMessage,
} from '../utils/errors'

interface UseTtsModelRuntimeOptions {
  initialModelId: string
  preload: () => void
}

/** Own native model discovery, installation, progress, and runtime tuning. */
export function useTtsModelRuntime({ initialModelId, preload }: UseTtsModelRuntimeOptions) {
  const [modelId, setModelIdState] = useState(initialModelId)
  const [capabilities, setCapabilities] = useState<NativeTtsCapabilities | null>(null)
  const [statuses, setStatuses] = useState<Record<string, NativeTtsModelStatus>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [busyId, setBusyId] = useState('')
  const busy = useRef(false)
  const requests = useRef(new Map<string, number>())
  const models = capabilities?.models.length ? capabilities.models : FALLBACK_TTS_MODELS
  const packs = useMemo(() => {
    const groups = new Map<string, typeof models>()
    for (const model of models) {
      const key = model.storageKey ?? model.id
      const group = groups.get(key)
      if (group) {
        group.push(model)
      } else {
        groups.set(key, [model])
      }
    }
    return Array.from(groups.values())
  }, [models])
  const keyFor = useCallback((id: string) => models.find(model => model.id === id)?.storageKey ?? id, [models])
  const selectedKey = keyFor(modelId)
  const selectedStatus = errors[selectedKey] ? null : statuses[selectedKey]
  const modelStatus = selectedStatus && busyId && keyFor(busyId) === selectedKey
    ? {
      ...selectedStatus,
      installing: true,
    }
    : selectedStatus ?? null
  const [modelProgress, setModelProgress] = useState<NativeTtsModelInstallProgress | null>(null)
  const [threadCount, setThreadCount] = useState(1)
  const [silmaProbeRunning, setSilmaProbeRunning] = useState(false)
  const initializeRuntimeSettings = useCallback(async () => {
    const nextCapabilities = await getNativeTtsCapabilities()
    const maxThreadCount = Math.max(1, nextCapabilities.maxThreadCount)
    const defaultThreadCount = Math.min(
      maxThreadCount,
      Math.max(1, nextCapabilities.defaultThreadCount),
    )
    setCapabilities({
      ...nextCapabilities,
      defaultThreadCount,
      maxThreadCount,
    })
    setThreadCount(defaultThreadCount)
  }, [])

  const refreshStatus = useCallback(async (id: string) => {
    const key = keyFor(id)
    const version = (requests.current.get(key) ?? 0) + 1
    requests.current.set(key, version)
    try {
      const status = await getNativeTtsModelStatus(id)
      if (requests.current.get(key) === version) {
        setStatuses(current => ({
          ...current,
          [key]: status,
        }))
        setErrors(current => ({
          ...current,
          [key]: '',
        }))
      }
      return status
    } catch (error) {
      if (requests.current.get(key) === version) {
        setErrors(current => ({
          ...current,
          [key]: nativeTtsErrorMessage(error),
        }))
      }
      return null
    }
  }, [keyFor])

  const refreshCatalog = useCallback(() => {
    if (capabilities?.available) {
      for (const [model] of packs) {
        void refreshStatus(model.id)
      }
    }
  }, [capabilities?.available, packs, refreshStatus])

  useEffect(() => {
    void initializeRuntimeSettings()
  }, [initializeRuntimeSettings])

  useEffect(() => {
    if (capabilities) {
      void refreshStatus(modelId)
    }
  }, [capabilities, modelId, refreshStatus])

  useEffect(() => {
    let cancelled = false
    const subscription = listenNativeTtsModelInstallProgress(progress => {
      if (!cancelled) {
        setModelProgress(progress)
      }
    })
    return () => {
      cancelled = true
      void subscription.then(unlisten => unlisten())
    }
  }, [])

  const changeFiles = useCallback(async (id: string, operation: 'install' | 'remove') => {
    if (busy.current) {
      return
    }
    busy.current = true
    setBusyId(id)
    setModelProgress(null)
    let failure = ''
    try {
      if (operation === 'install') {
        setModelProgress({
          modelId: id,
          status: 'starting',
          message: i18n.t('tts.setup.preparingDownload'),
          downloadedBytes: 0,
          totalBytes: statuses[keyFor(id)]?.archiveBytes ?? 0,
          percent: 0,
        })
        await installNativeTtsModel(id)
        preload()
      } else {
        await removeNativeTtsModel(id)
      }
      logTtsDiagnostic('[tts-native] model ' + operation + ' completed', { modelId: id })
    } catch (error) {
      failure = nativeTtsErrorMessage(error)
      logTtsDiagnostic('[tts-native] model ' + operation + ' failed', {
        modelId: id,
        error: nativeTtsErrorDetail(error),
      }, 'error')
    } finally {
      await refreshStatus(id)
      setModelProgress(failure ? {
        modelId: id,
        status: 'error',
        message: failure,
        downloadedBytes: 0,
        totalBytes: 0,
        percent: 0,
      } : null)
      busy.current = false
      setBusyId('')
    }
  }, [keyFor, preload, refreshStatus, statuses])

  const probeSilmaSidecar = useCallback(async () => {
    if (silmaProbeRunning) {
      return
    }
    setSilmaProbeRunning(true)
    try {
      const result = await probeNativeSilmaSidecar()
      logTtsDiagnostic('[tts-native] SILMA sidecar probe passed', { ...result })
    } catch (error) {
      logTtsDiagnostic('[tts-native] SILMA sidecar probe failed', {
        error: nativeTtsErrorDetail(error),
      }, 'error')
    } finally {
      setSilmaProbeRunning(false)
    }
  }, [silmaProbeRunning])

  useEffect(() => {
    if (window.requestIdleCallback) {
      const handle = window.requestIdleCallback(() => preload(), { timeout: 4000 })
      return () => window.cancelIdleCallback(handle)
    }
    const timeout = window.setTimeout(() => preload(), 1500)
    return () => window.clearTimeout(timeout)
  }, [preload])

  const maxThreadCount = capabilities?.maxThreadCount ?? 1
  const changeThreadCount = useCallback((nextThreadCount: number) => {
    setThreadCount(Math.min(maxThreadCount, Math.max(1, nextThreadCount)))
  }, [maxThreadCount])

  return {
    defaultThreadCount: capabilities?.defaultThreadCount ?? 1,
    downloads: {
      packs,
      statuses,
      errors,
      available: capabilities?.available,
      unavailableReason: capabilities?.reason,
      modelProgress,
      busyId,
      refreshCatalog,
      changeFiles,
    },
    maxThreadCount,
    modelId,
    models,
    modelStatus,
    modelStatusError: errors[selectedKey] || (capabilities?.available === false && capabilities.reason) || undefined,
    onThreadCountChange: changeThreadCount,
    probeSilmaSidecar,
    setModelId: setModelIdState,
    silmaProbeRunning,
    threadCount,
  }
}
