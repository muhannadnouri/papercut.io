import {
  useEffect,
  useState,
} from 'react'
import {
  getTranslationHardware,
  type TranslationHardware,
} from '../api/nativeTranslation'

const storageKey = 'papercut.translationPreferences.v1'
const defaults = {
  hardwareAcceleration: true,
  twoPassages: false,
}

function readPreferences(): typeof defaults {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? '{}')
    return {
      hardwareAcceleration: saved.hardwareAcceleration !== false,
      twoPassages: saved.twoPassages === true,
    }
  } catch {
    return defaults
  }
}

export function useTranslationHardware(enabled: boolean) {
  const [preferences, setPreferences] = useState(readPreferences)
  const [hardware, setHardware] = useState<TranslationHardware | 'failed' | null>(null)
  useEffect(() => {
    if (!enabled) {
      return
    }
    let current = true
    getTranslationHardware().then(
      result => {
        if (current) {
          setHardware(result)
        }
      },
      () => {
        if (current) {
          setHardware('failed')
        }
      },
    )
    return () => {
      current = false
    }
  }, [enabled])

  function changePreference(key: keyof typeof defaults, value: boolean) {
    const next = {
      ...preferences,
      [key]: value,
    }
    setPreferences(next)
    try {
      localStorage.setItem(storageKey, JSON.stringify(next))
    } catch {
      // Keep the current session usable when the platform disables storage.
    }
  }

  const detected = hardware === 'failed' ? null : hardware
  const gpu = preferences.hardwareAcceleration && detected?.gpuName
  const parallelAvailable = Boolean(gpu && detected?.supportsTwoPassages)
  return {
    preferences,
    changePreference,
    parallelAvailable,
    loading: hardware === null && preferences.hardwareAcceleration,
    failed: hardware === 'failed',
    noGpu: detected?.gpuName === null,
    device: gpu ? gpu + ' (GPU)' : 'CPU',
    hardwareAcceleration: Boolean(gpu),
    twoPassages: parallelAvailable && preferences.twoPassages,
  }
}
