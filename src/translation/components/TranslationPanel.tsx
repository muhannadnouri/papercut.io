import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import {
  ModelsIcon,
  RetryIcon,
} from '../../components/icons'
import { useState } from 'react'
import type { SearchOpenTarget } from '../../types/search'
import { DraftPassage, LiveDraftDialog } from './LiveDraftDialog'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { SettingsIcon } from '../../components/SettingsIcon/SettingsIcon'
import { Panel } from '../../components/Panel/Panel'
import { TranslatedDocumentsPanel } from './TranslatedDocumentsPanel'
import { formatLanguageLabel, formatStatusLabel, supportsTranslation } from '../utils/presentation'
import { useTranslationHardware } from '../hooks/useTranslationHardware'
import './TranslationPanel.css'
import { decidePassageReview, type PassageReview } from '../api/nativeTranslation'
import type {
  TranslatedDocumentInfo,
  TranslationCapabilities,
  TranslationCheckpoint,
  TranslationDeleteResult,
  TranslationJobProgress,
  TranslationModelStatus,
  TranslationStartRequest,
  TranslationStartResult,
} from '../api/nativeTranslation'

export interface TranslationSeedDocument {
  title: string
  url: string
  format?: string
  language?: string
}

interface TranslationPanelProps {
  checkpoints: TranslationCheckpoint[]
  onDiscardCheckpoint: (request: TranslationStartRequest) => Promise<void>
  capabilities: TranslationCapabilities | null
  deleteState: TranslationDeleteResult | null
  error: string
  loading: boolean
  modelOperationBusy: boolean
  onManageModels: () => void
  reopenSetupRequest?: number
  modelStatuses: Record<string, TranslationModelStatus>
  selectedDocument: TranslationSeedDocument | null
  startState: {
    retryingOriginals?: boolean
    terminalStatus?: 'cancelled' | 'failed'
    documentTitle?: string
    cancelling: boolean
    checking: boolean
    jobId: string
    progress: TranslationJobProgress | null
    result: TranslationStartResult | null
    message: string
  }
  translatedDocuments: TranslatedDocumentInfo[]
  onCancelTranslation: () => Promise<void>
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onOpenTranslatedDocument: (url: string, target?: SearchOpenTarget) => void | Promise<void>
  onStartTranslationPreflight: (request: TranslationStartRequest, documentTitle: string) => Promise<void>
  refresh: () => Promise<void>
}

export function TranslationPanel({
  checkpoints,
  onDiscardCheckpoint,
  capabilities,
  deleteState,
  error,
  loading,
  modelOperationBusy,
  onManageModels,
  reopenSetupRequest = 0,
  modelStatuses,
  selectedDocument: seedDocument,
  startState,
  translatedDocuments,
  onCancelTranslation,
  onDeleteTranslatedDocument,
  onOpenTranslatedDocument,
  onStartTranslationPreflight,
  refresh,
}: TranslationPanelProps) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const modelOptions = capabilities?.models ?? []
  const [preferredModel, setPreferredModel] = useState(() => {
    try { return localStorage.getItem('papercut.translationModel') } catch { return null }
  })
  const installedModels = modelOptions.filter(model => model.available && modelStatuses[model.id]?.installed)
  const selectedModel = capabilities?.available
    ? installedModels.find(model => model.id === preferredModel) ?? installedModels[0] ?? modelOptions.find(model => model.available)
    : undefined
  const setupSummary = installedModels.length > 0 && selectedModel
    ? selectedModel.name
    : capabilities?.available ? t('translation.models.downloadRequired')
      : t(loading ? 'translation.status.checking' : 'translation.status.unavailable')
  const activeModelId = selectedModel?.id ?? ''
  const desktop = ['linux', 'macos', 'windows'].includes(capabilities?.platform ?? '')
  const hasHardwareSettings = Boolean(selectedModel?.available)
  const hardware = useTranslationHardware(hasHardwareSettings)
  const hardwareSummary = hasHardwareSettings && (
    <div className="translation-hardware-summary" role="status">
      {hardware.loading
        ? t('translation.hardware.checking')
        : t(hardware.twoPassages ? 'translation.hardware.twoPassageSummary' : 'translation.hardware.onePassageSummary', { device: hardware.device })}
      {hardware.failed && <small>{t('translation.hardware.probeFailed')}</small>}
    </div>
  )
  const [manuallyOpened, setManuallyOpened] = useState(false)
  const [closedSetupRequest, setClosedSetupRequest] = useState(reopenSetupRequest)
  const setupOpen = manuallyOpened || reopenSetupRequest !== closedSetupRequest
  function closeSetup() {
    setManuallyOpened(false)
    setClosedSetupRequest(reopenSetupRequest)
  }
  // Local-only dismissal of finished status messages; a new message (different
  // key) reappears without needing hook state changes.
  const [dismissedStatusKeys, setDismissedStatusKeys] = useState<string[]>([])
  const [sourceChoice, setSourceChoice] = useState<{ url: string; language: string } | null>(null)
  const [targetLanguage, setTargetLanguage] = useState('en')
  const sourceLanguages = selectedModel?.sourceLanguages ?? []
  const targetLanguages = selectedModel?.targetLanguages ?? []
  const declaredLanguage = seedDocument?.language?.trim().toLowerCase().split('-')[0]
  const sourceLanguage = sourceChoice && sourceChoice.url === seedDocument?.url && sourceLanguages.includes(sourceChoice.language)
    ? sourceChoice.language
    : declaredLanguage
  const activeSourceLanguage = sourceLanguages.find(language => language === sourceLanguage) ?? sourceLanguages[0] ?? ''
  const activeTargetLanguage = targetLanguages.includes(targetLanguage) ? targetLanguage : targetLanguages[0] ?? 'en'
  const activeQualityMode = selectedModel?.defaultQualityMode
    ?? capabilities?.defaultQualityMode
    ?? 'balanced'
  const selectedDocument = translatedDocuments.some(doc => doc.documentUrl === seedDocument?.url) ? null : seedDocument
  const hasMatchingCheckpoint = checkpoints.some(({ request }) =>
    !request.retryVariantId && request.documentUrl === selectedDocument?.url && request.modelId === activeModelId &&
    request.sourceLanguage === activeSourceLanguage && request.targetLanguage === activeTargetLanguage &&
    request.qualityMode === activeQualityMode)
  const supportedDocument = supportsTranslation(selectedDocument?.format)
  const modelNameById = new Map(modelOptions.map(model => [model.id, model.name]))
  const jobStatusKey = 'job:' + startState.jobId + ':' + startState.message
  // Dismiss this specific result so a later operation can display a different message.
  const dismissStatus = (key: string) => {
    setDismissedStatusKeys((previous) => (previous.includes(key) ? previous : [...previous, key]))
  }
  const showJobStatus =
    (startState.checking || Boolean(startState.message)) && !(startState.result && dismissedStatusKeys.includes(jobStatusKey))
  const backendUnavailable = Boolean(capabilities && !capabilities.available)
  const jobFailed = !startState.checking && !startState.result && Boolean(startState.message)
  const jobCancelled = jobFailed && (startState.terminalStatus ?? startState.progress?.status) === 'cancelled'
  const coverage = startState.result ?? startState.progress
  const preKept = coverage?.preKeptFragments ?? startState.progress?.preKeptFragments ?? 0
  const coverageMessage = coverage?.translatedPassages !== undefined && coverage.retainedOriginals !== undefined
    ? t(startState.retryingOriginals ? 'translation.progress.retryCoverage' : 'translation.progress.coverage', {
        translated: coverage.translatedPassages,
        retained: Math.max(0, coverage.retainedOriginals - preKept),
      })
    : undefined
  const partial = (startState.result?.retainedOriginals ?? 0) > 0
  const unchanged = startState.result?.status === 'unchanged'
  const jobMessage = startState.result
    ? coverageMessage ?? (partial
      ? t('translation.status.savedWithOriginals', { count: startState.result.retainedOriginals })
      : t('translation.status.translationCompleteMessage'))
    : startState.cancelling
      ? t('translation.status.cancellingJob')
      : startState.checking && !startState.progress
        ? t('translation.status.preparingJob')
        : startState.message

  return (
    <Panel
      className="translation-panel"
      ariaLabel={t('translation.documents.ariaLabel')}
      title={t('translation.documents.title')}
      meta={t('translation.documents.savedCount', { count: translatedDocuments.length })}
      defaultOpen
    >
      <div className="translation-body">
      {modelOptions.length > 0 && !startState.checking && (
        <button type="button" className="audiobooks-setup-button" aria-haspopup="dialog"
          onClick={() => setManuallyOpened(true)}>
          <span className="audiobooks-setup-button-icon"><SettingsIcon /></span>
          <span className="audiobooks-setup-button-main">
            <strong className="audiobooks-setup-button-title">{t('translation.models.setup')}</strong>
            <small className="audiobooks-setup-button-summary" dir="auto">{setupSummary}</small>
          </span>
        </button>
      )}
      {(error || backendUnavailable || showJobStatus) && (
        <div className="translation-status-stack">
          {error && (
            <div className="translation-alert translation-alert-error" role="alert">
              <span className="translation-alert-message">{error}</span>
              <button
                type="button"
                className="translation-retry-btn"
                disabled={loading}
                onClick={() => { void refresh() }}
              >
                <RetryIcon className="translation-action-icon" />
                {t('translation.retry')}
              </button>
            </div>
          )}

          {backendUnavailable && capabilities && (
            <div className="translation-alert">
              <span>{t('translation.status.unavailableReason')}</span>
            </div>
          )}

          {showJobStatus && (
            <div className="translation-alert translation-job-card">
              <div className="translation-job-summary" role="status">
                <strong>
                  {startState.result
                    ? t(unchanged ? 'translation.documents.unchanged' : partial ? 'translation.status.partialTranslationSaved' : 'translation.status.translationComplete')
                    : jobCancelled ? t('translation.progress.status.cancelled')
                      : jobFailed ? t('translation.status.translationFailed') : t(startState.retryingOriginals ? 'translation.status.retryInProgress' : 'translation.status.translationInProgress')}
                </strong>
                {startState.checking && <strong className="translation-job-title">{startState.documentTitle ?? selectedDocument?.title}</strong>}
                {startState.result && (
                  <button
                    type="button"
                    className="translation-alert-dismiss"
                    aria-label={t('translation.status.dismissTranslation')}
                    onClick={() => dismissStatus(jobStatusKey)}
                  >
                    ×
                  </button>
                )}
                {(startState.result || !startState.progress || startState.cancelling || jobFailed) && (
                  <span className="translation-alert-message" title={jobMessage}>
                    {startState.checking && !startState.progress && <span className="spinner" aria-hidden="true" />}
                    {jobMessage}
                  </span>
                )}
                {startState.progress && !partial && (
                  <TranslationProgressMeter progress={startState.progress} t={t} />
                )}
                {startState.checking && coverageMessage && <small>{coverageMessage}</small>}
                {preKept > 0 && <small>{t('translation.progress.extraFragments', { count: preKept })}</small>}
              </div>
              {startState.checking && !startState.cancelling && startState.progress?.review && (
                <ReviewPassage key={startState.jobId + ':' + startState.progress.review.id}
                  jobId={startState.jobId} review={startState.progress.review} />
              )}
              <div className="translation-action-row">
                {((startState.checking && !startState.cancelling) || startState.result?.documentUrl) &&
                  startState.jobId && startState.progress?.liveDraftBlocks !== undefined && (
                  <LiveDraftDialog key={startState.jobId} jobId={startState.jobId}
                    total={startState.progress.liveDraftBlocks} active={startState.checking && !startState.cancelling}
                    activityLabel={isTerminalProgress(startState.progress.status) ? undefined : formatStatusLabel(startState.progress.status, t)}
                    documentTitle={startState.documentTitle} onCancelTranslation={onCancelTranslation}
                    savedUrl={startState.result?.documentUrl} onOpenSaved={onOpenTranslatedDocument} />
                )}
                {startState.checking && (
                  <button
                    type="button"
                    className="translation-cancel-btn"
                    disabled={startState.cancelling}
                    onClick={() => { void onCancelTranslation() }}
                  >
                    {startState.cancelling ? t('translation.workbench.cancelling') : t('common.cancel')}
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {!startState.checking && checkpoints.map(({ request, title, completed, total }) => (
        <div className="translation-selected-document translation-saved-row" key={JSON.stringify([request.documentUrl, request.modelId, request.sourceLanguage, request.targetLanguage, request.qualityMode, request.retryVariantId])}>
          <div className="translation-saved-info">
            <strong>{title}</strong>
            <span>{formatLanguageLabel(request.sourceLanguage, locale, t)} → {formatLanguageLabel(request.targetLanguage, locale, t)} · {modelNameById.get(request.modelId) ?? request.modelId}</span>
            <span>{t('translation.recovery.progress', { completed, total })}</span>
          </div>
          <div className="translation-action-row translation-saved-actions">
            <button type="button" disabled={loading || !capabilities?.available || !installedModels.some(m => m.id === request.modelId) ||
              modelOperationBusy || (hasHardwareSettings && hardware.loading)}
              onClick={() => { void onStartTranslationPreflight({ ...request, resume: true }, title) }}>
              {t(request.retryVariantId ? 'translation.recovery.resumeRetry' : 'translation.recovery.resume')}
            </button>
            <button type="button" disabled={loading || modelOperationBusy}
              onClick={() => { void onDiscardCheckpoint(request) }}>
              {t('translation.recovery.discard')}
            </button>
          </div>
        </div>
      ))}

      {selectedModel && !startState.checking && selectedDocument && (
        <div className="translation-selected-document">
          <span className="translation-kicker">{t('translation.workbench.selectedDocument')}</span>
          <strong>{selectedDocument.title}</strong>
          <span>
            {t('translation.workbench.documentCopy', {
              format: formatDocumentFormat(selectedDocument.format, t),
            })}
          </span>
          <div
            className="translation-preflight-controls"
            aria-label={t('translation.workbench.readinessOptions')}
          >
            <label>
              <span>{t('translation.workbench.source')}</span>
              <select
                value={activeSourceLanguage}
                disabled={sourceLanguages.length <= 1}
                onChange={(event) => { setSourceChoice({ url: selectedDocument.url, language: event.target.value }) }}
              >
                {sourceLanguages.map((language) => (
                  <option key={language} value={language}>
                    {formatLanguageLabel(language, locale, t)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              <span>{t('translation.workbench.target')}</span>
              <select
                value={activeTargetLanguage}
                disabled={targetLanguages.length <= 1}
                onChange={(event) => { setTargetLanguage(event.target.value) }}
              >
                {targetLanguages.map((language) => (
                  <option key={language} value={language}>
                    {formatLanguageLabel(language, locale, t)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          {!supportedDocument ? (
            <p role="status">{t('translation.workbench.supportedFormats')}</p>
          ) : !modelStatuses[activeModelId]?.installed && (
            <p role="status">{t('translation.errors.modelNotInstalled')}</p>
          )}
          <div className="translation-action-row">
            {!hasMatchingCheckpoint && <button
              type="button"
              disabled={
                modelOperationBusy ||
                (hasHardwareSettings && hardware.loading) ||
                !activeModelId ||
                !supportedDocument ||
                !modelStatuses[activeModelId]?.installed
              }
              title={t('translation.workbench.runTitle')}
              onClick={() => {
                void onStartTranslationPreflight({
                  documentUrl: selectedDocument.url,
                  sourceLanguage: activeSourceLanguage,
                  targetLanguage: activeTargetLanguage,
                  modelId: activeModelId,
                  qualityMode: activeQualityMode,
                  hardwareAcceleration: hardware.hardwareAcceleration,
                  twoPassages: hardware.twoPassages,
                }, selectedDocument.title)
              }}
            >
              {t('translation.workbench.run')}
            </button>}
            {!setupOpen && hardwareSummary}
          </div>
        </div>
      )}

      {setupOpen && modelOptions.length > 0 && (
        <AppDialog title={t('translation.models.setup')} className="audiobooks-setup-dialog"
          showCloseButton onCancel={closeSetup}>
          <div className="audio-setup-panel">
            <section className="audio-setup-group">
              <h4 id="translation-setup-model-label" className="audio-setup-group-title">{t('translation.models.model')}</h4>
              {capabilities?.available && installedModels.length > 1 && (
                <select className="translation-setup-model" aria-labelledby="translation-setup-model-label" value={activeModelId}
                  onChange={event => {
                    const id = event.target.value
                    setPreferredModel(id)
                    try { localStorage.setItem('papercut.translationModel', id) } catch { /* Session choice still applies. */ }
                  }}>
                  {installedModels.map(model => <option key={model.id} value={model.id}>{model.name}</option>)}
                </select>
              )}
              {capabilities?.available && installedModels.length === 1 && <strong dir="auto">{installedModels[0].name}</strong>}
              <button type="button" className="translation-manage-models" aria-haspopup="dialog" onClick={() => {
                closeSetup()
                onManageModels()
              }}>
                <ModelsIcon className="app-settings-data-icon" />{t(capabilities?.available && installedModels.length === 0 ? 'translation.models.chooseModel' : 'common.manageModels')}
              </button>
            </section>
            {hasHardwareSettings && <>
              {hardwareSummary}
              <details className="audio-setup-group audio-setup-advanced translation-hardware-options">
                <summary className="setup-advanced-summary">
                  <ChevronIcon direction="end" />
                  <span className="audio-setup-group-title">{t('translation.hardware.advanced')}</span>
                </summary>
                <label>
                  <span>{t('translation.hardware.acceleration')}</span>
                  <span className="app-switch">
                    <input type="checkbox" role="switch" checked={!hardware.noGpu && hardware.preferences.hardwareAcceleration}
                      disabled={hardware.noGpu} aria-describedby={hardware.noGpu ? 'translation-no-gpu' : undefined}
                      onChange={event => hardware.changePreference('hardwareAcceleration', event.target.checked)} />
                    <span aria-hidden="true" />
                  </span>
                </label>
                {hardware.noGpu && <small id="translation-no-gpu">{t('translation.hardware.noGpu')}</small>}
                <label>
                  <span>{t('translation.hardware.twoPassages')}</span>
                  <span className="app-switch">
                    <input type="checkbox" role="switch" checked={hardware.twoPassages} disabled={!hardware.parallelAvailable}
                      aria-describedby="translation-parallel-help"
                      onChange={event => hardware.changePreference('twoPassages', event.target.checked)} />
                    <span aria-hidden="true" />
                  </span>
                </label>
                <small id="translation-parallel-help">
                  {t(hardware.parallelAvailable ? 'translation.hardware.memoryFallback' : 'translation.hardware.parallelRequiresGpu')}
                </small>
              </details>
            </>}
          </div>
        </AppDialog>
      )}

      <TranslatedDocumentsPanel
        showEmptyHint={!!selectedModel && !selectedDocument && !startState.checking && !checkpoints.length}
        canExport={desktop}
        translatedDocuments={translatedDocuments}
        modelNameById={modelNameById}
        retryDisabled={doc => loading || startState.checking || !doc.qualityMode || !installedModels.some(model => model.id === doc.modelId) ||
          !modelStatuses[doc.modelId]?.installed || modelOperationBusy ||
          (hasHardwareSettings && hardware.loading)}
        onRetry={doc => {
          if (!doc.qualityMode) { return }
          void onStartTranslationPreflight({
            retryVariantId: doc.id,
            documentUrl: doc.sourceDocumentUrl,
            sourceLanguage: doc.sourceLanguage,
            targetLanguage: doc.targetLanguage,
            modelId: doc.modelId,
            qualityMode: doc.qualityMode,
            hardwareAcceleration: hardware.hardwareAcceleration,
            twoPassages: false,
          }, doc.title)
        }}
        deleteState={deleteState}
        onDeleteTranslatedDocument={onDeleteTranslatedDocument}
        onOpenTranslatedDocument={onOpenTranslatedDocument}
      />
      </div>
    </Panel>
  )
}

function isTerminalProgress(status: string) {
  return ['stored', 'ready', 'completed', 'needs-review', 'cancelled', 'failed'].includes(status)
}

// Expose indeterminate progress during startup and a settled meter for terminal states.
function TranslationProgressMeter({
  progress,
  t,
}: {
  progress: TranslationJobProgress
  t: TFunction
}) {
  const statusLabel = formatStatusLabel(progress.status, t)
  const indeterminate = progress.totalSegments <= 0 &&
    !isTerminalProgress(progress.status)

  return (
    <div className="translation-job-progress">
      <div className="translation-job-progress-header">
        <span>{indeterminate && <span className="spinner" aria-hidden="true" />}{statusLabel}</span>
        {!indeterminate && <span>{progress.percent}%</span>}
      </div>
      {!indeterminate && <div
        className="translation-progress-meter"
        role="progressbar"
        aria-label={t('translation.progress.job', { percent: progress.percent })}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={progress.percent}
        aria-valuetext={statusLabel}
      >
        <span style={{ width: progress.percent + '%' }} />
      </div>}
      {progress.totalSegments > 0 && <small>
        {t('translation.progress.counts', {
          completedSegments: progress.completedSegments,
          totalSegments: progress.totalSegments,
        })}
      </small>}
      {progress.device && <small>{t('translation.progress.device', { device: progress.device })}</small>}
    </div>
  )
}

// Use the generic document label when the selected Library entry omits the format.
function formatDocumentFormat(format: string | undefined, t: TFunction): string {
  if (!format) return t('translation.workbench.document')
  return format.toUpperCase()
}


function ReviewPassage({ jobId, review }: { jobId: string; review: PassageReview }) {
  const { t, i18n } = useTranslation()
  const [sending, setSending] = useState(false)
  const [failed, setFailed] = useState(false)
  async function choose(useEnglish: boolean) {
    setSending(true)
    setFailed(false)
    try {
      await decidePassageReview(jobId, review.id, useEnglish)
    } catch {
      setFailed(true)
      setSending(false)
    }
  }
  return <section aria-label={t('translation.passageReview.title')} className="translation-passage-review">
    <p>{t('translation.passageReview.hint')}</p>
    <div className="translation-review-columns">
      {[review.original, review.english].map(block => <div key={block.language}>
        <strong>{formatLanguageLabel(block.language, i18n.resolvedLanguage ?? i18n.language, t)}</strong>
        <DraftPassage block={block} reveal={false} />
      </div>)}
    </div>
    {failed && <p role="alert">{t('translation.passageReview.failed')}</p>}
    <div className="translation-action-row">
      <button type="button" className="translation-retry-btn" disabled={sending} onClick={() => void choose(true)}>{t('translation.passageReview.use')}</button>
      <button type="button" className="translation-retry-btn" disabled={sending} onClick={() => void choose(false)}>{t('translation.passageReview.keep')}</button>
    </div>
  </section>
}
