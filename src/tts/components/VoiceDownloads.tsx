import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import {
  useEffect,
  useState,
} from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import type { NativeTtsModelInstallProgress } from '../api/nativeTts'
import type { useTtsModelRuntime } from '../hooks/useTtsModelRuntime'
import { ModelInstallProgress } from '../../components/ModelInstallProgress'
import { ModelSetupStatus } from '../../components/AppDialog/ModelSetupField'
import { ModelActionIcon } from '../../components/icons'
import { getRecommendedTtsModel } from '../models'
import { modelOptionLabel } from '../models/presentation'
import { formatDownloadSize } from '../../utils/formatDownloadSize'

type VoiceDownloadsProps = ReturnType<typeof useTtsModelRuntime>['downloads'] & {
  contextModelId?: string
  inUseModelIds: string[]
}

function progressMessage(progress: NativeTtsModelInstallProgress, t: TFunction) {
  switch (progress.status) {
    case 'error': return progress.message
    case 'installed': return t('tts.setup.installed')
    case 'verifying': return t('settings.searchModel.verifying')
    case 'extracting': return t('tts.audiobooks.extracting')
    case 'downloading': return t('tts.setup.downloadingModel')
    case 'starting': return t('tts.audiobooks.startingDownload')
    default: return progress.message
  }
}

export function VoiceDownloads({
  packs, statuses, errors, available, unavailableReason, modelProgress,
  busyId, contextModelId, inUseModelIds, refreshCatalog, changeFiles,
}: VoiceDownloadsProps) {
  const { t, i18n } = useTranslation()
  const [confirmId, setConfirmId] = useState('')
  useEffect(refreshCatalog, [refreshCatalog])
  const selectedPack = packs.find(group => group.some(model => model.id === contextModelId))
  const otherPacks = packs.filter(group => group !== selectedPack)
  function renderPack(group: VoiceDownloadsProps['packs'][number]) {
    const alias = group.find(item => item.id === contextModelId)
    const model = alias ?? group[0]
    const key = group[0].storageKey ?? group[0].id
    const name = alias ? modelOptionLabel(alias, getRecommendedTtsModel(group, alias.language)?.id, t) : model.name
    const status = statuses[key]
    const progress = group.some(item => item.id === modelProgress?.modelId) ? modelProgress : null
    const inUse = group.some(item => inUseModelIds.includes(item.id))
    const activeProgress = progress && progress.status !== 'error' && progress.status !== 'installed' ? progress : null
    const installing = Boolean(status?.installing || activeProgress)
    const removing = !progress && group.some(item => item.id === busyId)
    const locked = Boolean(busyId || installing || errors[key] || !status)
    const canRemove = Boolean(status?.hasStoredFiles)
    const runtimeMissing = model.family === 'silma-f5' && status?.runtimeInstalled === false
    const installLabel = t(installing ? 'tts.setup.downloadingModel' : 'common.download')
    const removeLabel = t(removing ? 'settings.searchModel.removing' : 'common.removeModel')
    const bytes = status?.installed ? status.installedBytes : status?.archiveBytes
    return <div key={key} className="manage-models-row">
      <div className="manage-models-info">
        <div className="manage-models-heading">
          <strong>{name}</strong>
          {status?.installed && !installing && <ModelSetupStatus installed status={t('tts.setup.installed')} />}
        </div>
        <small>{group.map(item => item.languageLabel).join(', ')}
          {bytes ? ' · ' + formatDownloadSize(bytes, i18n.resolvedLanguage ?? i18n.language) : ''}
        </small>
        {status?.sourceLabel && <small title={status.sourceUrl}>{status.sourceLabel}</small>}
        {inUse && <small>{t('tts.setup.modelInUse')}</small>}
        {runtimeMissing && <small>{t('tts.setup.installRuntimeNote')} {status?.runtimeMessage}</small>}
        {model.family === 'silma-f5' && !status?.installed && <small>{t('tts.setup.largeDownloadNote')}</small>}
      </div>
      <div className="manage-models-actions">
        {!activeProgress && status && (!status.installed || runtimeMissing) && (status.installSupported
          ? <button type="button" className="manage-models-install" disabled={locked}
            aria-label={installLabel + ': ' + model.name}
            onClick={() => void changeFiles(model.id, 'install')}>
            <ModelActionIcon action={installing ? 'busy' : 'download'} />{installLabel}
          </button>
          : <small>{status.message || t('tts.setup.manualInstall')}</small>)}
        {canRemove && <button type="button" className="manage-models-remove"
          aria-label={removing ? removeLabel : t('common.removeModelLabel', { name: model.name })}
          disabled={locked || inUse} onClick={() => setConfirmId(model.id)}>
          <ModelActionIcon action={removing ? 'busy' : 'remove'} />{removeLabel}
        </button>}
      </div>
      {canRemove && confirmId === model.id && <div className="manage-models-progress">
        <p>{t('tts.setup.confirmRemoveVoice', { name: model.name })}</p>
        <div className="manage-models-actions">
          <button type="button" onClick={() => setConfirmId('')}>
            <ModelActionIcon action="cancel" />{t('common.cancel')}
          </button>
          <button type="button" className="app-dialog-danger" disabled={locked || inUse}
            onClick={() => {
              setConfirmId('')
              void changeFiles(model.id, 'remove')
            }}>
            <ModelActionIcon action="remove" />{t('common.removeModel')}
          </button>
        </div>
      </div>}
      {errors[key] && <div className="manage-models-progress" role="alert">
        <span>{errors[key]}</span>
        <button type="button" onClick={refreshCatalog}>
          <ModelActionIcon action="retry" />{t('common.retry')}
        </button>
      </div>}
      {activeProgress && <div className="manage-models-progress" role="status">
        <ModelInstallProgress progress={activeProgress} locale={i18n.resolvedLanguage ?? i18n.language}
          phaseLabel={progressMessage(activeProgress, t)} t={t} />
      </div>}
      {progress?.status === 'error' && <div className="manage-models-progress">
        <div className="audiobook-status audiobook-status-error" role="alert" dir="auto">{progress.message}</div>
      </div>}
      {progress?.status === 'installed' && !status?.installed && <div className="manage-models-progress" role="status">
        {t('tts.setup.installed')}
      </div>}
    </div>
  }

  return <section className="manage-models-group" aria-label={t('tts.setup.speechModel')}>
    <h3>{t('tts.setup.speechModel')}</h3>
    {available === undefined && <p role="status">{t('settings.searchModel.loading')}</p>}
    {available === false && <p role="status">{unavailableReason}</p>}
    {available && selectedPack && renderPack(selectedPack)}
    {available && (selectedPack
      ? otherPacks.length > 0 && <details className="manage-models-other" key={'other-' + contextModelId}>
        <summary className="setup-advanced-summary"><ChevronIcon direction="end" />{t('settings.otherModels')}</summary>
        {otherPacks.map(renderPack)}
      </details>
      : packs.map(renderPack))}
  </section>
}
