import type { TFunction } from 'i18next'
import { TTS_MODEL_PRESENTATION } from '../models'
import type { TtsModelInfo } from '../types'

// Keep translated badges here; model identities and native capabilities stay unchanged.
export function modelOptionLabel(model: TtsModelInfo, recommendedId: string | undefined, t: TFunction): string {
  const labels = [model.name]
  const presentation = TTS_MODEL_PRESENTATION[model.id]
  if (presentation?.small) {
    labels.push(t('tts.setup.smallModel'))
  }
  if (presentation?.experimental) {
    labels.push(t('settings.experimental'))
  }
  if (model.id === recommendedId) {
    labels.push(t('tts.setup.recommended'))
  }
  return labels.join(' · ')
}
