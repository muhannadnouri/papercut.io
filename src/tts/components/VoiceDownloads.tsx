import {
  useEffect,
  useState,
} from 'react'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import type { NativeTtsModelInstallProgress } from '../api/nativeTts'
import type { useTtsModelRuntime } from '../hooks/useTtsModelRuntime'
import { formatDownloadSize } from '../../utils/formatDownloadSize'

type VoiceDownloadsProps = ReturnType<typeof useTtsModelRuntime>['downloads'] & {
  inUseModelIds: string[]
}

function progressMessage(progress: NativeTtsModelInstallProgress, t: TFunction) {
  switch (progress.status) {
    case 'error': return progress.message
    case 'installed': return t('tts.setup.installed')
    case 'extracting': return t('tts.audiobooks.extracting')
    case 'downloading': return t('tts.audiobooks.downloadingPercent', { percent: progress.percent })
    case 'starting': return t('tts.audiobooks.startingDownload')
    default: return progress.message
  }
}

export function VoiceDownloads({
  packs, statuses, errors, available, unavailableReason, modelProgress,
  busyId, inUseModelIds, refreshCatalog, changeFiles,
}: VoiceDownloadsProps) {
  const { t, i18n } = useTranslation()
  const [confirmId, setConfirmId] = useState('')
  useEffect(refreshCatalog, [refreshCatalog])
  return <section className="manage-models-group" aria-label={t('tts.setup.speechModel')}>
    <h3>{t('tts.setup.speechModel')}</h3>
    {available === undefined && <p role="status">{t('settings.searchModel.loading')}</p>}
    {available === false && <p role="status">{unavailableReason}</p>}
    {available && packs.map(group => {
      const [model] = group
      const key = model.storageKey ?? model.id
      const status = statuses[key]
      const progress = group.some(item => item.id === modelProgress?.modelId) ? modelProgress : null
      const inUse = group.some(item => inUseModelIds.includes(item.id))
      const locked = Boolean(busyId || status?.installing || errors[key] || !status)
      const canRemove = Boolean(status?.hasStoredFiles)
      const runtimeMissing = model.family === 'silma-f5' && status?.runtimeInstalled === false
      const installLabel = t(runtimeMissing ? 'tts.setup.installSilma'
        : model.family === 'silma-f5' ? 'tts.setup.downloadSilma' : 'tts.setup.downloadModel')
      const bytes = status?.installed ? status.installedBytes : status?.archiveBytes
      return <div key={key} className="manage-models-row">
        <div className="manage-models-info">
          <strong>{model.name}</strong>
          <small>{group.map(item => item.languageLabel).join(', ')}
            {bytes ? ' · ' + formatDownloadSize(bytes, i18n.resolvedLanguage ?? i18n.language) : ''}
          </small>
          {status?.sourceLabel && <small title={status.sourceUrl}>{status.sourceLabel}</small>}
          {status?.installed && <small>{t('tts.setup.installed')}</small>}
          {inUse && <small>{t('tts.setup.modelInUse')}</small>}
          {runtimeMissing && <small>{t('tts.setup.installRuntimeNote')} {status?.runtimeMessage}</small>}
          {model.family === 'silma-f5' && !status?.installed && <small>{t('tts.setup.largeDownloadNote')}</small>}
        </div>
        <div className="manage-models-actions">
          {status && (!status.installed || runtimeMissing) && (status.installSupported
            ? <button type="button" className="manage-models-install" disabled={locked}
              aria-label={installLabel + ': ' + model.name}
              onClick={() => void changeFiles(model.id, 'install')}>{installLabel}</button>
            : <small>{status.message || t('tts.setup.manualInstall')}</small>)}
          {canRemove && <button type="button" className="manage-models-remove"
            aria-label={t('translation.models.removeLabel', { name: model.name })}
            disabled={locked || inUse} onClick={() => setConfirmId(model.id)}>{t('translation.models.remove')}</button>}
        </div>
        {canRemove && confirmId === model.id && <div className="manage-models-progress">
          <p>{t('tts.setup.confirmRemoveVoice', { name: model.name })}</p>
          <div className="manage-models-actions">
            <button type="button" onClick={() => setConfirmId('')}>{t('common.cancel')}</button>
            <button type="button" className="app-dialog-danger" disabled={locked || inUse}
              onClick={() => {
                setConfirmId('')
                void changeFiles(model.id, 'remove')
              }}>{t('translation.models.remove')}</button>
          </div>
        </div>}
        {errors[key] && <div className="manage-models-progress" role="alert">
          <span>{errors[key]}</span>
          <button type="button" onClick={refreshCatalog}>{t('common.retry')}</button>
        </div>}
        {progress && <div className="manage-models-progress">
          <div className={progress.status === 'error' ? 'audiobook-status audiobook-status-error' : 'audiobook-status'}
            role={progress.status === 'error' ? 'alert' : 'status'}>
            <span dir="auto">{progressMessage(progress, t)}</span>
            {progress.status !== 'error' && progress.status !== 'installed' && (
              <progress max={100} value={progress.percent} aria-label={installLabel} />
            )}
          </div>
        </div>}
      </div>
    })}
  </section>
}
