import { useState } from 'react'
import type { TranslationCapabilities, TranslationModelStatus } from '../api/nativeTranslation'

const storageKey = 'papercut.translationModel'

export function useTranslationModelChoice(
  capabilities: TranslationCapabilities | null,
  modelStatuses: Record<string, TranslationModelStatus>,
) {
  const [preferredModel, setPreferredModel] = useState(() => {
    try { return localStorage.getItem(storageKey) } catch { return null }
  })
  const availableModels = (capabilities?.models ?? []).filter(model => model.available)
  const installedModels = availableModels.filter(model => modelStatuses[model.id]?.installed)
  const selectedModel = capabilities?.available
    ? availableModels.find(model => model.id === preferredModel) ?? installedModels[0] ?? availableModels[0]
    : undefined

  function chooseModel(id: string) {
    setPreferredModel(id)
    try { localStorage.setItem(storageKey, id) } catch { /* Session choice still applies. */ }
  }

  return { availableModels, installedModels, selectedModel, chooseModel }
}
