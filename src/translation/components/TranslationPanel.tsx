import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import { DocumentIcon, RetryIcon } from '../../components/icons'
import { useState } from 'react'
import type { SearchOpenTarget } from '../../types/search'
import { DraftPassage, LiveDraftDialog } from './LiveDraftDialog'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { ModelSetupField } from '../../components/AppDialog/ModelSetupField'
import { PanelSetupButton } from '../../components/Panel/PanelSetupButton'
import { Panel } from '../../components/Panel/Panel'
import { TranslatedDocumentsPanel } from './TranslatedDocumentsPanel'
import { formatLanguageLabel, formatStatusLabel, isTerminalTranslationProgress } from '../utils/presentation'
import { useTranslationHardware } from '../hooks/useTranslationHardware'
import type { TranslationStartState } from '../hooks/useTranslationManager'
import { useTranslationModelChoice } from '../hooks/useTranslationModelChoice'
import './TranslationPanel.css'
import { decidePassageReview, type PassageReview } from '../api/nativeTranslation'
import type {
  TranslatedDocumentInfo,
  TranslationCapabilities,
  TranslationCheckpoint,
  TranslationJobProgress,
  TranslationModelStatus,
  TranslationStartRequest,
} from '../api/nativeTranslation'

interface TranslationPanelProps {
  checkpoints: TranslationCheckpoint[]
  onDiscardCheckpoint: (request: TranslationStartRequest) => Promise<void>
  onDismissTranslationResult: () => void
  capabilities: TranslationCapabilities | null
  exportingDocumentId: string
  error: string
  loading: boolean
  modelOperationBusy: boolean
  onManageModels: () => void
  onTranslateText: () => void
  reopenSetupRequest?: number
  modelStatuses: Record<string, TranslationModelStatus>
  startState: TranslationStartState
  translatedDocuments: TranslatedDocumentInfo[]
  onCancelTranslation: () => Promise<void>
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onExportTranslatedDocument: (doc: TranslatedDocumentInfo) => Promise<void>
  onOpenTranslatedDocument: (url: string, target?: SearchOpenTarget) => void | Promise<void>
  onStartTranslationPreflight: (request: TranslationStartRequest, documentTitle: string) => Promise<void>
  refresh: () => Promise<void>
}

export function TranslationPanel({
  checkpoints,
  onDiscardCheckpoint,
  onDismissTranslationResult,
  capabilities,
  exportingDocumentId,
  error,
  loading,
  modelOperationBusy,
  onManageModels,
  onTranslateText,
  reopenSetupRequest = 0,
  modelStatuses,
  startState,
  translatedDocuments,
  onCancelTranslation,
  onDeleteTranslatedDocument,
  onExportTranslatedDocument,
  onOpenTranslatedDocument,
  onStartTranslationPreflight,
  refresh,
}: TranslationPanelProps) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const modelOptions = capabilities?.models ?? []
  const { availableModels, installedModels, selectedModel, chooseModel } = useTranslationModelChoice(capabilities, modelStatuses)
  const activeModelId = selectedModel?.id ?? ''
  const modelStatus = modelStatuses[activeModelId]
  const modelInstalled = Boolean(modelStatus?.installed && !modelStatus.installing)
  const modelStatusLabel = t(!selectedModel ? 'translation.status.unavailable'
    : modelStatus?.installing ? 'translation.status.downloadingModel'
      : modelInstalled ? 'translation.models.installed' : 'translation.models.downloadRequired')
  const setupSummary = selectedModel ? (
    <>
      <span aria-hidden="true">🤖 </span><bdi>{selectedModel.name}</bdi>
      {' · '}{modelInstalled && <span aria-hidden="true">✓ </span>}{modelStatusLabel}
    </>
  ) : t(loading ? 'translation.status.checking' : 'translation.status.unavailable')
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
  const isHardwareCheckPending = hasHardwareSettings && hardware.loading

  /** Resume uses the checkpoint's model even if setup has since changed. */
  function canResumeCheckpoint(modelId: string): boolean {
    const isCheckpointModelInstalled = installedModels.some(model => model.id === modelId)
    return capabilities?.available === true && isCheckpointModelInstalled &&
      !loading && !modelOperationBusy && !isHardwareCheckPending
  }

  const modelNameById = new Map(modelOptions.map(model => [model.id, model.name]))
  const showJobStatus =
    startState.checking || (Boolean(startState.message) && !startState.resultDismissed)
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
      className="translation-panel saved-media-panel"
      ariaLabel={t('translation.documents.ariaLabel')}
      title={t('translation.documents.title')}
      meta={translatedDocuments.length > 0
        ? t('translation.documents.savedCount', { count: translatedDocuments.length })
        : undefined}
      defaultOpen
    >
      <div className="translation-body">
      {modelOptions.length > 0 && !startState.checking && (
        <div className="translation-setup-actions">
          {capabilities?.available && <button type="button"
            className="panel-action-button translation-text-entry" aria-haspopup="dialog" onClick={onTranslateText}>
            <DocumentIcon />
            {t('translation.request.textTitle')}
          </button>}
          <PanelSetupButton title={t('translation.models.setup')} summary={setupSummary}
            onClick={() => setManuallyOpened(true)} />
        </div>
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
                {startState.checking && <strong className="translation-job-title"><bdi>{startState.documentTitle}</bdi></strong>}
                {startState.result && (
                  <button
                    type="button"
                    className="translation-alert-dismiss"
                    aria-label={t('translation.status.dismissTranslation')}
                    onClick={onDismissTranslationResult}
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
                {startState.progress && !startState.result && (
                  <TranslationProgressMeter progress={startState.progress}
                    active={startState.checking && !startState.cancelling} t={t} />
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
                    activityLabel={isTerminalTranslationProgress(startState.progress.status) ? undefined : formatStatusLabel(startState.progress.status, t)}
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
        <div className="translation-checkpoint translation-saved-row" key={JSON.stringify([request.documentUrl, request.modelId, request.sourceLanguage, request.targetLanguage, request.qualityMode, request.retryVariantId])}>
          <div className="translation-saved-info">
            <strong><bdi>{title}</bdi></strong>
            <span>{formatLanguageLabel(request.sourceLanguage, locale, t)} → {formatLanguageLabel(request.targetLanguage, locale, t)} · {modelNameById.get(request.modelId) ?? request.modelId}</span>
            <span>{t('translation.recovery.progress', { completed, total })}</span>
          </div>
          <div className="translation-action-row translation-saved-actions">
            <button type="button"
                disabled={!canResumeCheckpoint(request.modelId)}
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

      {setupOpen && modelOptions.length > 0 && (
        <AppDialog title={t('translation.models.setup')} className="model-setup-dialog"
          showCloseButton onCancel={closeSetup}>
          <div className="model-setup-panel">
            <section className="model-setup-group" aria-label={t('translation.models.ariaLabel')}>
              <ModelSetupField
                className="translation-model-field"
                label={t('translation.models.model')}
                value={activeModelId}
                status={modelStatusLabel}
                installed={modelInstalled}
                disabled={!selectedModel}
                onChange={chooseModel}
                onManageModels={() => {
                  closeSetup()
                  onManageModels()
                }}
              >
                {!selectedModel && <option value="">{t('translation.status.unavailable')}</option>}
                {capabilities?.available && availableModels.map(model => (
                  <option key={model.id} value={model.id}>{model.name}</option>
                ))}
              </ModelSetupField>
            </section>
            {hasHardwareSettings && <>
              {hardwareSummary}
              <details className="model-setup-group model-setup-advanced translation-hardware-options">
                <summary className="setup-advanced-summary">
                  <ChevronIcon direction="end" />
                  <span className="model-setup-group-title">{t('translation.hardware.advanced')}</span>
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
        showEmptyHint={!!selectedModel && !startState.checking && !checkpoints.length}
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
        exportingDocumentId={exportingDocumentId}
        onDeleteTranslatedDocument={onDeleteTranslatedDocument}
        onExportTranslatedDocument={onExportTranslatedDocument}
        onOpenTranslatedDocument={onOpenTranslatedDocument}
      />
      </div>
    </Panel>
  )
}

// Expose indeterminate progress during startup, before there is a passage total.
function TranslationProgressMeter({
  progress,
  active,
  t,
}: {
  progress: TranslationJobProgress
  active: boolean
  t: TFunction
}) {
  const statusLabel = formatStatusLabel(progress.status, t)
  const terminal = isTerminalTranslationProgress(progress.status)
  const indeterminate = progress.totalSegments <= 0 && !terminal

  return (
    <div className="translation-job-progress">
      <div className="translation-job-progress-header">
        <span>{indeterminate && <span className="spinner" aria-hidden="true" />}{statusLabel}</span>
        {!indeterminate && <span>{progress.percent}%</span>}
      </div>
      {!indeterminate && <div
        className="translation-progress-meter"
        data-progress-sweeping={active && progress.percent < 100 && !terminal
          && progress.status !== 'awaiting-review' ? '' : undefined}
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
        <strong>{block === review.original
          ? t('translation.passageReview.original', { language: formatLanguageLabel(block.language, i18n.resolvedLanguage ?? i18n.language, t) })
          : t('translation.passageReview.english')}</strong>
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
