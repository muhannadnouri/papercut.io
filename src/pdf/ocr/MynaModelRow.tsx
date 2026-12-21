import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { ModelActionIcon } from '../../components/icons'
import { ModelInstallProgress } from '../../components/ModelInstallProgress'
import { formatDownloadSize } from '../../utils/formatDownloadSize'
import type { useMynaModel } from './useMynaModel'

export function MynaModelRow({ model }: { model: ReturnType<typeof useMynaModel> }) {
  const { t, i18n } = useTranslation()
  const [confirmRemove, setConfirmRemove] = useState(false)
  const { status, busy, stopping, error, progress } = model
  if (!status) {
    const failed = status === null
    return <div className="manage-models-row">
      <div className="manage-models-info">
        <strong>Myna</strong>
        <small role="status">{t(failed ? 'common.mynaStatusFailed' : 'settings.searchModel.loading')}</small>
      </div>
      {failed && <div className="manage-models-actions">
        <button type="button" onClick={() => void model.refresh()}>{t('common.retry')}</button>
      </div>}
      {error && <small role="alert" dir="auto">{error}</small>}
    </div>
  }
  const installLabel = t(status.downloadPending ? 'common.mynaResumeDownload'
    : status.hasFiles ? 'common.mynaRepairDownload' : 'common.download')
  const locale = i18n.resolvedLanguage ?? i18n.language
  return <div className="manage-models-row">
    <div className="manage-models-info">
      <strong>Myna</strong>
      <small>{t('common.mynaModelDescription')}</small>
      <small>{t(status.installed ? 'common.mynaModelInstalled' : 'common.mynaModelDownloadSize', {
        size: formatDownloadSize(status.downloadBytes, locale),
      })}</small>
    </div>
    <div className="manage-models-actions">
      {busy === 'install' && <button type="button" disabled={stopping}
        onClick={() => void model.cancel()}>{t('common.cancel')}</button>}
      {!status.installed && busy !== 'install' && <button type="button" className="manage-models-download"
        aria-label={installLabel + ': Myna'} disabled={Boolean(busy)}
        onClick={() => void model.mutate('install')}><ModelActionIcon action="download" />{installLabel}</button>}
      {status.hasFiles && !confirmRemove && <button type="button" className="manage-models-remove"
        aria-label={t('common.removeModelLabel', { name: 'Myna' })} disabled={Boolean(busy)}
        onClick={() => setConfirmRemove(true)}><ModelActionIcon action="remove" />{t('common.removeModel')}</button>}
      {confirmRemove && <>
        <button type="button" onClick={() => setConfirmRemove(false)}>{t('common.cancel')}</button>
        <button type="button" className="manage-models-remove" onClick={() => {
          setConfirmRemove(false)
          void model.mutate('remove')
        }}>{t('common.removeModel')}</button>
      </>}
    </div>
    {confirmRemove && <p className="manage-models-progress">{t('common.mynaModelRemoveDescription')}</p>}
    {busy === 'install' && <div className="manage-models-progress" role="status">
      <ModelInstallProgress progress={progress} locale={locale} t={t}
        phaseLabel={stopping ? t('library.status.stopping') : undefined} />
    </div>}
    {error && <small className="manage-models-progress" role="alert" dir="auto">{error}</small>}
  </div>
}
