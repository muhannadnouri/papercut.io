import type { TFunction } from 'i18next'
import { formatDownloadSize } from '../utils/formatDownloadSize'

export function ModelInstallProgress({ progress, locale, t, phaseLabel }: {
  progress: {
    status: string
    message: string
    downloadedBytes: number
    totalBytes: number
    percent: number
  } | null
  phaseLabel?: string
  locale: string
  t: TFunction
}) {
  const downloading = progress?.status === 'downloading'
  const label = phaseLabel ?? (downloading ? t('translation.status.downloadingModel')
    : progress?.status === 'verifying' ? t('translation.status.verifyingModel')
      : !progress || progress.status === 'starting' ? t('translation.status.preparingModel') : progress.message)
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
      data-progress-sweeping={percent < 100 ? '' : undefined}
      aria-label={phaseLabel ?? t('translation.progress.modelDownload', { percent })}
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
      <span style={{ width: percent + '%' }} />
    </div>
  </>
}
