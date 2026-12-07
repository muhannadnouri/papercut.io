import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import type { NativeTtsModelStatus } from '../api/nativeTts'
import { previewNativeTtsVoice } from '../api/nativeTts'
import {
  getRecommendedTtsModel,
  getTtsPreviewText,
} from '../models'
import { ModelsIcon } from '../../components/icons'
import { modelOptionLabel } from '../models/presentation'
import { nativeTtsErrorMessage } from '../utils/errors'
import {
  DEFAULT_SILMA_NFE_STEP,
  LIBTASHKEEL_TEXT_PREPROCESSOR,
  SILMA_NFE_STEP_OPTIONS,
  TEXT_PREPROCESSOR_NONE,
  type TextPreprocessorInfo,
  type TtsModelInfo,
  type TtsVoice,
  type TtsVoiceInfo,
} from '../types'

const HIGH_THREAD_COUNT_WARNING_THRESHOLD = 4

interface SelectOption {
  label: string
  value: string | number
}

const LANGUAGE_LABELS: Record<string, { label: string;
  sortKey: string }> = {
  ar: {
    label: 'العربية (Arabic)',
    sortKey: 'Arabic',
  },
  en: {
    label: 'English',
    sortKey: 'English',
  },
  es: {
    label: 'Español (Spanish)',
    sortKey: 'Spanish',
  },
  fr: {
    label: 'Français (French)',
    sortKey: 'French',
  },
  hi: {
    label: 'हिन्दी (Hindi)',
    sortKey: 'Hindi',
  },
  it: {
    label: 'Italiano (Italian)',
    sortKey: 'Italian',
  },
  pt: {
    label: 'Português (Brasil) - Portuguese (Brazil)',
    sortKey: 'Portuguese',
  },
  zh: {
    label: '中文（普通话） - Chinese (Mandarin)',
    sortKey: 'Chinese',
  },
}

// The model metadata can be locale-specific (`ar-JO`) even when the UI should
// present one human language. Keep the full model id intact and group only the
// language dropdown by base language; the model dropdown carries dialect/engine detail.
function getLanguageOption(model: TtsModelInfo): { label: string;
  value: string } {
  const value = model.language.split('-')[0].toLowerCase() || model.language
  const languageLabel = LANGUAGE_LABELS[value]?.label
    ?? model.languageLabel
  return {
    label: languageLabel,
    value,
  }
}

export interface AudioSetupPanelProps {
  appliedThreadCount: number | null
  debugEnabled?: boolean
  defaultThreadCount: number
  maxThreadCount: number
  modelId: string
  models: TtsModelInfo[]
  modelStatus: NativeTtsModelStatus | null
  modelStatusError?: string
  onDiagnosticsChange?: (enabled: boolean) => void
  onOpenManageModels?: () => void
  onModelChange: (modelId: string) => void
  onProbeSilmaSidecar?: () => void
  onPreviewStart: () => void
  onSilmaNfeStepChange: (nfeStep: number) => void
  onTextPreprocessorChange: (textPreprocessor: string) => void
  onThreadCountChange: (threadCount: number) => void
  onVoiceChange: (voice: TtsVoice) => void
  silmaProbeRunning?: boolean
  silmaNfeStep: number
  textPreprocessor: string
  textPreprocessors: TextPreprocessorInfo[]
  threadCount: number
  voice: TtsVoice
  voices: TtsVoiceInfo[]
}

export function AudioSetupPanel({
  appliedThreadCount,
  debugEnabled = false,
  defaultThreadCount,
  maxThreadCount,
  modelId,
  models,
  modelStatus,
  modelStatusError,
  onDiagnosticsChange,
  onOpenManageModels,
  onModelChange,
  onProbeSilmaSidecar,
  onPreviewStart,
  onSilmaNfeStepChange,
  onTextPreprocessorChange,
  onThreadCountChange,
  onVoiceChange,
  silmaProbeRunning = false,
  silmaNfeStep,
  textPreprocessor,
  textPreprocessors,
  threadCount,
  voice,
  voices,
}: AudioSetupPanelProps) {
  const { t } = useTranslation()
  const advancedDetailsRef = useRef<HTMLDetailsElement | null>(null)
  const previewAudioRef = useRef<HTMLAudioElement | null>(null)
  const previewRequestRef = useRef(0)
  const previewUrlRef = useRef<string | null>(null)
  const [previewState, setPreviewState] = useState<{
    selection: string
    status: 'idle' | 'loading' | 'playing'
  }>({
    selection: '',
    status: 'idle',
  })
  const [previewError, setPreviewError] = useState<{ selection: string,
    message: string } | null>(null)
  const modelStateId = useId()
  const previewReasonId = useId()
  const threadOptions = Array.from({ length: maxThreadCount }, (_, index) => index + 1)
  const showHighThreadWarning = threadCount > HIGH_THREAD_COUNT_WARNING_THRESHOLD
  const hasTextProcessing = textPreprocessors.length > 1
  const selectedModel = models.find((model) => model.id === modelId) ?? models[0]
  const isSilmaModel = selectedModel?.family === 'silma-f5'
  const availability = modelAvailability(modelStatus, isSilmaModel, modelStatusError, t)
  const selectedLanguage = selectedModel ? getLanguageOption(selectedModel).value : ''
  const languageOptions = models.reduce<SelectOption[]>((options, model) => {
    const languageOption = getLanguageOption(model)
    const languageAlreadyAdded = options.some((option) => option.value === languageOption.value)
    if (!languageAlreadyAdded) {
      options.push(languageOption)
    }
    return options
  }, []).sort((a, b) => {
    const aSortKey = LANGUAGE_LABELS[String(a.value)]?.sortKey ?? a.label
    const bSortKey = LANGUAGE_LABELS[String(b.value)]?.sortKey ?? b.label
    return aSortKey.localeCompare(bSortKey)
  })
  const modelsForLanguage = selectedLanguage
    ? models.filter((model) => getLanguageOption(model).value === selectedLanguage)
    : models
  const recommendedModel = getRecommendedTtsModel(modelsForLanguage, selectedLanguage)
  const recommendedVoice = voices.find((item) => item.id === selectedModel?.defaultVoice)
  const previewSelection = [modelId, voice, textPreprocessor, silmaNfeStep].join('\0')
  const previewStatus = previewState.selection === previewSelection ? previewState.status : 'idle'
  const previewErrorMessage = previewError?.selection === previewSelection ? previewError.message : null
  // Keep active non-default behavior visible while Advanced is collapsed.
  const advancedSummary = [
    hasTextProcessing && textPreprocessor !== selectedModel?.defaultTextPreprocessor
      ? localizeTextPreprocessor(
        textPreprocessors.find((item) => item.id === textPreprocessor),
        t,
      ).name
      : '',
    threadCount !== defaultThreadCount
      ? `${showHighThreadWarning ? '⚠ ' : ''}${t('tts.setup.threadCount', { count: threadCount })}`
      : '',
    debugEnabled ? `${t('tts.setup.diagnostics')}: ${t('tts.setup.on')}` : '',
    isSilmaModel && silmaNfeStep !== DEFAULT_SILMA_NFE_STEP
      ? silmaNfeStepLabel(silmaNfeStep, t)
      : '',
  ].filter(Boolean).join(' · ')

  useEffect(() => {
    if (showHighThreadWarning && advancedDetailsRef.current) {
      advancedDetailsRef.current.open = true
    }
  }, [showHighThreadWarning])

  const clearPreviewAudio = useCallback(() => {
    previewRequestRef.current += 1
    previewAudioRef.current?.pause()
    previewAudioRef.current = null
    if (previewUrlRef.current) {
      URL.revokeObjectURL(previewUrlRef.current)
    }
    previewUrlRef.current = null
  }, [])
  const stopPreview = useCallback(() => {
    clearPreviewAudio()
    setPreviewState({
      selection: '',
      status: 'idle',
    })
  }, [clearPreviewAudio])

  useEffect(() => clearPreviewAudio, [clearPreviewAudio, previewSelection])

  const handlePreview = async () => {
    if (previewStatus === 'playing') {
      stopPreview()
      return
    }
    onPreviewStart()
    setPreviewState({
      selection: previewSelection,
      status: 'loading',
    })
    setPreviewError(null)
    const requestId = previewRequestRef.current + 1
    previewRequestRef.current = requestId
    try {
      const wav = await previewNativeTtsVoice({
        modelId,
        textPreprocessor,
        voice,
        text: getTtsPreviewText(selectedModel?.language ?? 'en'),
        speed: 1,
        threadCount,
        silmaNfeStep,
      })
      if (previewRequestRef.current !== requestId) {
        return
      }
      const url = URL.createObjectURL(new Blob([wav], { type: 'audio/wav' }))
      const audio = new Audio(url)
      previewUrlRef.current = url
      previewAudioRef.current = audio
      audio.onended = stopPreview
      await audio.play()
      if (previewRequestRef.current !== requestId) {
        return
      }
      setPreviewState({
        selection: previewSelection,
        status: 'playing',
      })
    } catch (error) {
      stopPreview()
      setPreviewError({
        selection: previewSelection,
        message: t('tts.setup.previewError', { message: nativeTtsErrorMessage(error) }),
      })
    }
  }

  return (
    <div className="audio-setup-panel">
      <section className="audio-setup-group" aria-label={t('tts.setup.voiceSettings')}>
        <h4 className="audio-setup-group-title">{t('tts.setup.voiceSection')}</h4>
        <div className="audio-settings-grid audio-settings-grid-main">
          <SelectField
            className="audio-field-language"
            label={'🌐 ' + t('tts.setup.language')}
            title={t('tts.setup.speechLanguage')}
            value={selectedLanguage}
            options={languageOptions}
            onChange={(language) => {
              const nextModel = getRecommendedTtsModel(models, language)
                ?? models.find((model) => getLanguageOption(model).value === language)
              if (nextModel) {
                onModelChange(nextModel.id)
              }
            }}
          />

          <div className="audio-field audio-field-model">
            <div className="audio-field-heading">
              <span>
                {'🤖 ' + t('tts.setup.model')}
                <span className={'audio-model-state' + (availability.ready ? ' audio-model-state-installed' : '')}
                  id={modelStateId} role="status">
                  {availability.ready && <CheckIcon />}
                  {availability.label}
                </span>
              </span>
            </div>
            <select
              className="tts-select"
              value={modelId}
              onChange={(event) => onModelChange(event.target.value)}
              aria-describedby={modelStateId}
              title={t('tts.setup.speechModel')}
            >
              {modelsForLanguage.map((model) => (
                <option key={model.id} value={model.id}>
                  {modelOptionLabel(model, recommendedModel?.id, t)}
                </option>
              ))}
            </select>
            {onOpenManageModels && (
              <button className="tts-btn" type="button" onClick={onOpenManageModels}>
                <ModelsIcon className="audio-manage-models-icon" />
                {t('common.manageModels')}
              </button>
            )}
          </div>

          <div className="audio-field audio-field-voice">
            <span>{'🔊 ' + t('tts.setup.voice')}</span>
            <select
              className="tts-select"
              value={voice}
              onChange={(event) => onVoiceChange(event.target.value as TtsVoice)}
              title={t('tts.setup.voice')}
            >
              {voices.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}{item.id === selectedModel?.defaultVoice ? ' · ' + t('tts.setup.recommended') : ''}
                </option>
              ))}
            </select>
            {voices.length === 1 && (
              <span className="audio-thread-meta" dir="auto">
                {t('tts.setup.singleVoice')}
              </span>
            )}
            {recommendedVoice && (
              <span className="audio-thread-meta" dir="auto">
                {t('tts.setup.recommendedVoice', { voice: recommendedVoice.name })}
              </span>
            )}
            {isSilmaModel && (
              <span className="audio-thread-meta">
                {t('tts.setup.silmaVoiceHelp')}
              </span>
            )}
            <button
              type="button"
              className="tts-btn audio-preview-button"
              onClick={() => void handlePreview()}
              disabled={!availability.ready || previewStatus === 'loading'}
              aria-describedby={availability.reason ? previewReasonId : availability.ready ? undefined : modelStateId}
              aria-busy={previewStatus === 'loading'}
              aria-pressed={previewStatus === 'playing'}
            >
              {previewStatus === 'loading'
                ? <span className="spinner audio-preview-spinner" aria-hidden="true" />
                : <PreviewIcon playing={previewStatus === 'playing'} />}
              <span aria-live="polite" aria-atomic="true">
                {previewStatus === 'loading'
                  ? t('tts.setup.generatingPreview')
                  : previewStatus === 'playing'
                    ? t('tts.setup.stopPreview')
                    : t('tts.setup.previewVoice')}
              </span>
            </button>
            {availability.reason && <span id={previewReasonId} className="audio-thread-meta" dir="auto">
              {availability.reason}
            </span>}
            {previewErrorMessage && <span className="audio-preview-error" role="alert" dir="auto">{previewErrorMessage}</span>}
          </div>

        </div>
      </section>

      <details ref={advancedDetailsRef} className="audio-setup-group audio-setup-advanced">
        <summary className="setup-advanced-summary">
          <ChevronIcon direction="end" />
          <span className="audio-setup-group-title">{t('tts.setup.advanced')}</span>
          {advancedSummary && (
            <span className="audio-setup-advanced-state" dir="auto">{advancedSummary}</span>
          )}
        </summary>
        <div className="audio-setup-advanced-grid">
          {hasTextProcessing && (
            <SelectField
              className="audio-field-text-processing"
              label={'✨ ' + t('tts.setup.textProcessing')}
              title={t('tts.setup.textProcessingTitle')}
              value={textPreprocessor}
              options={textPreprocessors.map((item) => ({
                label: localizeTextPreprocessor(item, t).name,
                value: item.id,
              }))}
              onChange={onTextPreprocessorChange}
            >
              <span className="audio-thread-meta">
                {localizeTextPreprocessor(
                  textPreprocessors.find((item) => item.id === textPreprocessor),
                  t,
                ).description}
              </span>
            </SelectField>
          )}
          <SelectField
            className="audio-field-threads"
            label={'🧵 ' + t('tts.setup.threads')}
            selectClassName="tts-threads"
            title={t('tts.setup.threadsTitle')}
            value={threadCount}
            options={threadOptions.map((count) => ({
              label: t('tts.setup.threadCount', { count }),
              value: count,
            }))}
            onChange={(value) => onThreadCountChange(Number(value))}
          >
            <span className="audio-thread-meta">
              {appliedThreadCount !== null
                ? t('tts.setup.threadSummaryApplied', {
                  default: defaultThreadCount,
                  max: maxThreadCount,
                  applied: appliedThreadCount,
                })
                : t('tts.setup.threadSummary', {
                  default: defaultThreadCount,
                  max: maxThreadCount,
                })}
            </span>
            {showHighThreadWarning && (
              <span className="audio-thread-warning" role="alert">
                {t('tts.setup.threadWarning')}
              </span>
            )}
          </SelectField>
          <label className="audio-field audio-field-diagnostics" title={t('tts.setup.diagnosticsTitle')}>
            <span>{'🧪 ' + t('tts.setup.diagnostics')}</span>
            <span className="audio-diagnostics-control">
              <span className="audio-diagnostics-value">{debugEnabled ? t('tts.setup.on') : t('tts.setup.off')}</span>
              <input
                type="checkbox"
                checked={debugEnabled}
                onChange={(event) => onDiagnosticsChange?.(event.target.checked)}
                disabled={!onDiagnosticsChange}
              />
              <span className="audio-diagnostics-switch" aria-hidden="true" />
            </span>
          </label>
          {isSilmaModel && (
            <SelectField
              className="audio-field-silma-quality"
              label={'🎚️ ' + t('tts.setup.silmaQuality')}
              title={t('tts.setup.silmaQualityTitle')}
              value={silmaNfeStep}
              options={SILMA_NFE_STEP_OPTIONS.map((step) => ({
                label: silmaNfeStepLabel(step, t),
                value: step,
              }))}
              onChange={(value) => onSilmaNfeStepChange(Number(value))}
            >
              <span className="audio-thread-meta">
                {t('tts.setup.qualityHelp')}
              </span>
            </SelectField>
          )}
          {isSilmaModel && onProbeSilmaSidecar && (
            <div className="audio-field audio-field-silma-probe">
              <span><span aria-hidden="true">🚗</span> {t('tts.setup.silmaSidecar')}</span>
              <button
                type="button"
                className="audio-probe-button"
                onClick={onProbeSilmaSidecar}
                disabled={silmaProbeRunning}
                title={t('tts.setup.probeTitle')}
              >
                {silmaProbeRunning ? t('tts.setup.probing') : t('tts.setup.probeSidecar')}
              </button>
            </div>
          )}
        </div>
      </details>
    </div>
  )
}

function modelAvailability(
  status: NativeTtsModelStatus | null,
  isSilma: boolean,
  error: string | undefined,
  t: TFunction,
): { label: string;
  ready?: boolean;
  reason?: string } {
  if (error) {
    return {
      label: t('library.documentInfo.unavailable'),
      reason: error,
    }
  }
  if (!status) {
    return { label: t('settings.searchModel.loading') }
  }
  if (status.installing) {
    return { label: t('tts.setup.installing') }
  }
  if (isSilma && !status.runtimeInstalled) {
    return {
      label: t('tts.audiobooks.runtimeMissing'),
      reason: t('tts.setup.runtimeMissing'),
    }
  }
  if (!status.installed) {
    return {
      label: t('tts.setup.notInstalled'),
      reason: t('tts.setup.previewModelRequired'),
    }
  }
  return {
    label: t('tts.setup.installed'),
    ready: true,
  }
}

function silmaNfeStepLabel(step: number, t: TFunction): string {
  if (step === 64) {
    return t('tts.setup.qualityHighest', { step })
  }
  if (step === 32) {
    return t('tts.setup.qualityHigh', { step })
  }
  if (step === 16) {
    return t('tts.setup.qualityBalanced', { step })
  }
  if (step === 12) {
    return t('tts.setup.qualityFast', { step })
  }
  if (step === 8) {
    return t('tts.setup.qualityFaster', { step })
  }
  return t('tts.setup.qualityFastest', { step })
}

function localizeTextPreprocessor(
  item: TextPreprocessorInfo | undefined,
  t: TFunction,
): Pick<TextPreprocessorInfo, 'name' | 'description'> {
  if (!item) {
    return {
      name: '',
      description: '',
    }
  }
  if (item.id === TEXT_PREPROCESSOR_NONE) {
    return {
      name: t('tts.setup.preprocessorOriginal'),
      description: item.description.includes('Arabic')
        ? t('tts.setup.preprocessorArabicOriginalDescription')
        : t('tts.setup.preprocessorOriginalDescription'),
    }
  }
  if (item.id === LIBTASHKEEL_TEXT_PREPROCESSOR) {
    return {
      name: t('tts.setup.preprocessorTashkeel'),
      description: t('tts.setup.preprocessorTashkeelDescription'),
    }
  }
  if (item.id === 'silma-default') {
    return {
      name: t('tts.setup.preprocessorSilma'),
      description: t('tts.setup.preprocessorSilmaDescription'),
    }
  }
  return item
}

function SelectField({
  children,
  className,
  label,
  onChange,
  options,
  selectClassName,
  title,
  value,
}: {
  children?: ReactNode
  className: string
  label: string
  onChange: (value: string) => void
  options: SelectOption[]
  selectClassName?: string
  title: string
  value: string | number
}) {
  return (
    <label className={'audio-field ' + className}>
      <span>{label}</span>
      <select
        className={'tts-select' + (selectClassName ? ' ' + selectClassName : '')}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        title={title}
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      {children}
    </label>
  )
}

function CheckIcon() {
  return (
    <svg className="audio-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="m4 12 5 5L20 6" fill="none" stroke="currentcolor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

function PreviewIcon({ playing }: { playing: boolean }) {
  return (
    <svg className="audio-preview-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d={playing ? 'M7 7h10v10H7z' : 'M8 5v14l11-7z'} />
    </svg>
  )
}
