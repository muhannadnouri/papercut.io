import { RetryIcon } from '../../components/icons'
import { useState } from 'react'
import type { SearchOpenTarget } from '../../types/search'
import { LiveDraftDialog } from './LiveDraftDialog'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { SettingsIcon } from '../../components/SettingsIcon/SettingsIcon'
import { Panel } from '../../components/Panel/Panel'
import { TranslatedDocumentsPanel } from './TranslatedDocumentsPanel'
import { formatLanguageLabel, formatStatusLabel } from '../utils/presentation'
import { useTranslationHardware } from '../hooks/useTranslationHardware'
import './TranslationPanel.css'
import type {
  TranslatedDocumentInfo,
  TranslationCapabilities,
  TranslationCheckpoint,
  TranslationDeleteResult,
  TranslationJobProgress,
  TranslationModelInstallProgress,
  TranslationModelInstallResult,
  TranslationModelInfo,
  TranslationModelRemoveResult,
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
  modelInstallState: {
    installingModelId: string
    progress: TranslationModelInstallProgress | null
    result: TranslationModelInstallResult | null
    message: string
  }
  modelRemoveState: {
    removingModelId: string
    result: TranslationModelRemoveResult | null
    message: string
  }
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
  onInstallTranslationModel: (modelId: string) => Promise<void>
  onRemoveTranslationModel: (modelId: string) => Promise<void>
  onStartTranslationPreflight: (request: TranslationStartRequest, documentTitle: string) => Promise<void>
  refresh: () => Promise<void>
}

// Derive runnable choices from native capabilities while keeping stored model files removable.
export function TranslationPanel({
  checkpoints,
  onDiscardCheckpoint,
  capabilities,
  deleteState,
  error,
  loading,
  modelInstallState,
  modelRemoveState,
  modelStatuses,
  selectedDocument: seedDocument,
  startState,
  translatedDocuments,
  onCancelTranslation,
  onDeleteTranslatedDocument,
  onOpenTranslatedDocument,
  onInstallTranslationModel,
  onRemoveTranslationModel,
  onStartTranslationPreflight,
  refresh,
}: TranslationPanelProps) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const statusLabel = loading
    ? t('translation.status.checking')
    : capabilities?.available
      ? t('translation.status.available')
      : t('translation.status.unavailable')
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
    : capabilities?.available ? t('translation.errors.modelNotInstalled') : statusLabel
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
  const [setupOpen, setSetupOpen] = useState(false)
  const [confirmingModelId, setConfirmingModelId] = useState('')
  const confirmingModel = modelOptions.find(model => model.id === confirmingModelId)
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
  const supportedDocument = Boolean(selectedDocument && ['html', 'epub'].includes(selectedDocument.format ?? ''))
  const modelNameById = new Map(modelOptions.map(model => [model.id, model.name]))
  const jobStatusKey = 'job:' + startState.jobId + ':' + startState.message
  const removeStatusKey = 'remove:' + modelRemoveState.message
  // Dismiss this specific result so a later operation can display a different message.
  const dismissStatus = (key: string) => {
    setDismissedStatusKeys((previous) => (previous.includes(key) ? previous : [...previous, key]))
  }
  const showJobStatus =
    (startState.checking || Boolean(startState.message)) && !(startState.result && dismissedStatusKeys.includes(jobStatusKey))
  const showInstallStatus = !modelInstallState.result && modelInstallState.progress?.status !== 'installed' &&
    Boolean(modelInstallState.installingModelId || modelInstallState.progress || modelInstallState.message)
  const showRemoveStatus =
    Boolean(modelRemoveState.message) &&
    !(modelRemoveState.result && dismissedStatusKeys.includes(removeStatusKey))
  const backendUnavailable = Boolean(capabilities && !capabilities.available)
  const jobFailed = !startState.checking && !startState.result && Boolean(startState.message)
  const jobCancelled = jobFailed && (startState.terminalStatus ?? startState.progress?.status) === 'cancelled'
  const installFailed =
    !modelInstallState.installingModelId &&
    !modelInstallState.result &&
    !modelInstallState.progress &&
    Boolean(modelInstallState.message)
  const removeFailed =
    !modelRemoveState.removingModelId &&
    !modelRemoveState.result &&
    Boolean(modelRemoveState.message)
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
  const removeMessage = modelRemoveState.result
    ? t('translation.status.modelRemovedMessage', {
        size: formatDownloadSize(modelRemoveState.result.bytesFreed, locale),
      })
    : modelRemoveState.removingModelId
      ? t('translation.status.removingModel')
      : modelRemoveState.message

  const installStatus = showInstallStatus && (
    <div className={'translation-alert' + (installFailed ? ' translation-alert-error' : '')}
      role={installFailed ? 'alert' : 'status'}>
      <strong>{t(installFailed ? 'translation.status.modelInstallFailed' : 'translation.status.modelInstall')}</strong>
      {installFailed
        ? <span className="translation-alert-message">{modelInstallState.message}</span>
        : <ModelInstallProgress progress={modelInstallState.progress} locale={locale} t={t} />}
    </div>
  )

  return (
    <Panel
      className="translation-panel"
      ariaLabel={t('translation.documents.ariaLabel')}
      title={t('translation.documents.title')}
      meta={[
        !startState.checking && statusLabel,
        t('translation.documents.savedCount', { count: translatedDocuments.length }),
      ].filter(Boolean).join(' · ') || undefined}
      defaultOpen
    >
      <div className="translation-body">
      {modelOptions.length > 0 && !startState.checking && (
        <button type="button" className="audiobooks-setup-button" aria-haspopup="dialog"
          onClick={() => setSetupOpen(true)}>
          <span className="audiobooks-setup-button-icon"><SettingsIcon /></span>
          <span className="audiobooks-setup-button-main">
            <strong className="audiobooks-setup-button-title">{t('translation.models.setup')}</strong>
            <small className="audiobooks-setup-button-summary" dir="auto">{setupSummary}</small>
          </span>
        </button>
      )}
      {(error || backendUnavailable || showJobStatus || (!setupOpen && showInstallStatus) || showRemoveStatus) && (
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
                      : jobFailed ? t('translation.status.translationFailed') : t('translation.status.translationInProgress')}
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

          {!setupOpen && installStatus}

          {showRemoveStatus && (
            <div
              className={'translation-alert' + (removeFailed ? ' translation-alert-error' : '')}
              role={removeFailed ? 'alert' : 'status'}
            >
              <strong>
                {modelRemoveState.result
                  ? t('translation.status.modelRemoved')
                  : removeFailed
                    ? t('translation.status.modelRemoveFailed')
                    : t('translation.status.modelRemove')}
              </strong>
              {modelRemoveState.result && (
                <button
                  type="button"
                  className="translation-alert-dismiss"
                  aria-label={t('translation.status.dismissModelRemove')}
                  onClick={() => dismissStatus(removeStatusKey)}
                >
                  ×
                </button>
              )}
              <span className="translation-alert-message">{removeMessage}</span>
            </div>
          )}
        </div>
      )}

      {!startState.checking && checkpoints.map(({ request, title, completed, total }) => (
        <div className="translation-selected-document" key={JSON.stringify([request.documentUrl, request.modelId, request.sourceLanguage, request.targetLanguage, request.qualityMode, request.retryVariantId])}>
          <strong>{title}</strong>
          <span>{formatLanguageLabel(request.sourceLanguage, locale, t)} → {formatLanguageLabel(request.targetLanguage, locale, t)} · {modelNameById.get(request.modelId) ?? request.modelId}</span>
          <span>{t('translation.recovery.progress', { completed, total })}</span>
          <div className="translation-action-row">
            <button type="button" disabled={loading || !capabilities?.available || !installedModels.some(m => m.id === request.modelId) ||
              Boolean(modelInstallState.installingModelId || modelRemoveState.removingModelId) || (hasHardwareSettings && hardware.loading)}
              onClick={() => { void onStartTranslationPreflight({ ...request, resume: true }, title) }}>
              {t('translation.recovery.resume')}
            </button>
            <button type="button" disabled={loading || Boolean(modelInstallState.installingModelId || modelRemoveState.removingModelId)}
              onClick={() => { void onDiscardCheckpoint(request) }}>
              {t('translation.recovery.discard')}
            </button>
          </div>
        </div>
      ))}

      {!selectedModel || startState.checking ? null : selectedDocument ? (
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
            <p role="status">{t('translation.workbench.htmlEpubOnly')}</p>
          ) : !modelStatuses[activeModelId]?.installed && (
            <p role="status">{t('translation.errors.modelNotInstalled')}</p>
          )}
          <div className="translation-action-row">
            {!hasMatchingCheckpoint && <button
              type="button"
              disabled={
                Boolean(modelInstallState.installingModelId) ||
                Boolean(modelRemoveState.removingModelId) ||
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
      ) : (
        <div className="translation-empty-state">
          <p>{t('translation.workbench.noDocument')}</p>
        </div>
      )}

      {setupOpen && modelOptions.length > 0 && !confirmingModel && (
        <AppDialog title={t('translation.models.setup')} description={setupSummary} className="audiobooks-setup-dialog"
          showCloseButton onCancel={() => setSetupOpen(false)}>
          <div className="audio-setup-panel">
            {installStatus}
            <section className="audio-setup-group">
              <h4 className="audio-setup-group-title">{t('translation.models.title')}</h4>
              {capabilities?.available && installedModels.length > 0 && (
                <label className="translation-setup-model">
                  <span>{t('translation.models.model')}</span>
                  <select disabled={installedModels.length === 1} value={activeModelId} onChange={event => {
                    const id = event.target.value
                    setPreferredModel(id)
                    try { localStorage.setItem('papercut.translationModel', id) } catch { /* Session choice still applies. */ }
                  }}>
                    {installedModels.map(model => <option key={model.id} value={model.id}>{model.name}</option>)}
                  </select>
                </label>
              )}
              <div className="translation-model-list">
                {modelOptions.map((model) => {
                  const size = formatModelSize(modelStatuses[model.id], locale)
                  return (
                    <div key={model.id} className="translation-model-item">
                      <div>
                        <strong title={model.notes}>{model.name}</strong>
                        {model.tier === 'compact' && <span>{t('translation.models.smallModelDescription')}</span>}
                        <span>{formatModelLanguagePair(model, locale, t)}{size ? ' · ' + size : ''}</span>
                      </div>
                      <TranslationModelInstallButton
                        model={model}
                        progress={modelInstallState.progress?.modelId === model.id ? modelInstallState.progress : null}
                        status={modelStatuses[model.id]}
                        disabled={Boolean(
                          modelInstallState.installingModelId ||
                          modelRemoveState.removingModelId ||
                          startState.checking || (!model.available && !modelStatuses[model.id]?.installed && !modelStatuses[model.id]?.hasStoredFiles)
                        )}
                        onInstall={onInstallTranslationModel}
                        onRequestRemove={setConfirmingModelId}
                        t={t}
                      />
                    </div>
                  )
                })}
              </div>
            </section>
            {hasHardwareSettings && <>
              {hardwareSummary}
              <details className="audio-setup-group audio-setup-advanced translation-hardware-options">
                <summary className="setup-advanced-summary"><span className="audio-setup-group-title">{t('translation.hardware.advanced')}</span></summary>
                <label>
                  <input type="checkbox" checked={!hardware.noGpu && hardware.preferences.hardwareAcceleration}
                    disabled={hardware.noGpu} aria-describedby={hardware.noGpu ? 'translation-no-gpu' : undefined}
                    onChange={event => hardware.changePreference('hardwareAcceleration', event.target.checked)} />
                  {t('translation.hardware.acceleration')}
                </label>
                {hardware.noGpu && <small id="translation-no-gpu">{t('translation.hardware.noGpu')}</small>}
                <label>
                  <input type="checkbox" checked={hardware.twoPassages} disabled={!hardware.parallelAvailable}
                    aria-describedby="translation-parallel-help"
                    onChange={event => hardware.changePreference('twoPassages', event.target.checked)} />
                  {t('translation.hardware.twoPassages')}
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
        canExport={desktop}
        translatedDocuments={translatedDocuments}
        modelNameById={modelNameById}
        retryDisabled={doc => loading || startState.checking || !doc.qualityMode || !installedModels.some(model => model.id === doc.modelId) ||
          !modelStatuses[doc.modelId]?.installed || Boolean(modelRemoveState.removingModelId || modelInstallState.installingModelId) ||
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

      {confirmingModel && (
        <AppDialog
          title={t('translation.confirmModelRemove.title')}
          description={t('translation.confirmModelRemove.description', {
            name: confirmingModel.name,
            size: formatModelSize(modelStatuses[confirmingModel.id], locale) || confirmingModel.sizeNotes,
          })}
          onCancel={() => setConfirmingModelId('')}
          actions={
            <>
              <button
                type="button"
                className="app-dialog-cancel"
                onClick={() => setConfirmingModelId('')}
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                className="app-dialog-danger"
                onClick={() => {
                  setConfirmingModelId('')
                  setSetupOpen(false)
                  void onRemoveTranslationModel(confirmingModel.id)
                }}
              >
                {t('translation.models.remove')}
              </button>
            </>
          }
        />
      )}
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

interface TranslationModelInstallButtonProps {
  disabled: boolean
  model: Pick<TranslationModelInfo, 'id' | 'name' | 'available'>
  progress: TranslationModelInstallProgress | null
  status?: TranslationModelStatus
  onInstall: (modelId: string) => Promise<void>
  onRequestRemove: (modelId: string) => void
  t: TFunction
}

// Keep removal available for partial model downloads.
function TranslationModelInstallButton({
  disabled,
  model,
  progress,
  status,
  onInstall,
  onRequestRemove,
  t,
}: TranslationModelInstallButtonProps) {
  const installing = (progress !== null && progress.status !== 'installed') || status?.installing
  const installButton = (
    <button
      type="button"
      className="translation-model-install-btn"
      aria-label={`${t('translation.models.install')}: ${model.name}`}
      disabled={disabled || installing || !model.available}
      onClick={() => { void onInstall(model.id) }}
    >
      {t('translation.models.install')}
    </button>
  )
  if (status?.installed || status?.hasStoredFiles) {
    return (
      <div className="translation-model-actions">
        <span className="translation-model-badge">{t(status.installed ? 'translation.models.installed' : 'translation.models.filesStored')}</span>
        {!status.installed && model.available && installButton}
        <button
          type="button"
          className="translation-model-remove-btn"
          disabled={disabled || installing}
          aria-label={t('translation.models.removeLabel', { name: model.name })}
          onClick={() => onRequestRemove(model.id)}
        >
          {t('translation.models.remove')}
        </button>
      </div>
    )
  }
  return installButton
}

// Use the generic document label when the selected Library entry omits the format.
function formatDocumentFormat(format: string | undefined, t: TFunction): string {
  if (!format) return t('translation.workbench.document')
  return format.toUpperCase()
}

// Preserve the catalog direction when displaying localized source and target names.
function formatModelLanguagePair(
  model: TranslationModelInfo,
  locale: string,
  t: TFunction,
): string {
  return (
    model.sourceLanguages.map((language) => formatLanguageLabel(language, locale, t)).join(', ') +
    ' → ' +
    model.targetLanguages.map((language) => formatLanguageLabel(language, locale, t)).join(', ')
  )
}

// Size only: installed/installing state is already carried by the row's
// badge or button, so repeating it in text would be redundant.
function formatModelSize(status: TranslationModelStatus | undefined, locale: string): string {
  if (!status) return ''
  const stored = status.installed || status.hasStoredFiles
  const bytes = stored ? status.installedBytes : status.archiveBytes
  // A known empty directory must not fall back to the full download estimate in confirmation.
  if (stored && bytes === 0) return new Intl.NumberFormat(locale).format(0) + ' MB'
  return bytes > 0 ? formatDownloadSize(bytes, locale) : ''
}

function ModelInstallProgress({ progress, locale, t }: {
  progress: TranslationModelInstallProgress | null
  locale: string
  t: TFunction
}) {
  const downloading = progress?.status === 'downloading'
  const label = downloading ? t('translation.status.downloadingModel')
    : progress?.status === 'verifying' ? t('translation.status.verifyingModel')
      : !progress || progress.status === 'starting' ? t('translation.status.preparingModel') : progress.message
  if (!downloading || progress.totalBytes <= 0) {
    return <span><span className="spinner" aria-hidden="true" />{label}</span>
  }
  const percent = progress.percent
  return <>
    <span>{label}</span>
    <div className="translation-job-progress-header">
      <span>{t('translation.progress.downloadSize', {
        downloaded: formatDownloadSize(progress.downloadedBytes, locale),
        total: formatDownloadSize(progress.totalBytes, locale),
      })}</span>
      <span>{new Intl.NumberFormat(locale, { style: 'percent' }).format(percent / 100)}</span>
    </div>
    <div className="translation-progress-meter" role="progressbar"
      aria-label={t('translation.progress.modelDownload', { percent })}
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
      <span style={{ width: percent + '%' }} />
    </div>
  </>
}

function formatDownloadSize(bytes: number, locale: string): string {
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte']
  let value = bytes
  let index = 0
  while (value >= 1000 && index < units.length - 1) {
    value /= 1000
    index++
  }
  return new Intl.NumberFormat(locale, {
    style: 'unit', unit: units[index], unitDisplay: 'short', maximumFractionDigits: 2,
  }).format(value)
}
