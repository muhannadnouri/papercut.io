import {
  type ReactNode,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { TranslationModelInfo, TranslationModelStatus } from '../translation/api/nativeTranslation'
import type { useTranslationManager } from '../translation/hooks/useTranslationManager'
import { ModelInstallProgress } from './ModelInstallProgress'
import { formatDownloadSize } from '../utils/formatDownloadSize'
import { formatLanguageLabel } from '../translation/utils/presentation'
import { ModelActionIcon } from './icons'
import { AppDialog } from './AppDialog/AppDialog'
import { ModelSetupStatus } from './AppDialog/ModelSetupField'
import { MynaModelRow } from '../pdf/ocr/MynaModelRow'
import type { useMynaModel } from '../pdf/ocr/useMynaModel'
import './ManageModelsDialog.css'

const modelSections = ['search', 'translation', 'audio', 'ocr'] as const
export type ModelSection = typeof modelSections[number]
const categoryIcons: Record<ModelSection, string> = {
  search: '🔍',
  translation: '🌐',
  audio: '🎧',
  ocr: '📄',
}

interface ManageModelsDialogProps {
  initialSection?: ModelSection
  searchDownloads?: ReactNode
  voiceDownloads?: ReactNode
  showOcr?: boolean
  mynaModel?: ReturnType<typeof useMynaModel>
  translation: ReturnType<typeof useTranslationManager>
  onClose: () => void
  onBack?: () => void
}

function modelSize(status: TranslationModelStatus | undefined, locale: string) {
  if (!status) {
    return ''
  }
  const stored = status.installed || status.hasStoredFiles
  const bytes = stored ? status.installedBytes : status.archiveBytes
  if (stored && bytes === 0) {
    return new Intl.NumberFormat(locale, {
      style: 'unit',
      unit: 'megabyte',
    }).format(0)
  }
  return bytes > 0 ? formatDownloadSize(bytes, locale) : ''
}

export function ManageModelsDialog({ translation, initialSection, searchDownloads, voiceDownloads, showOcr, mynaModel, onClose, onBack }: ManageModelsDialogProps) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const { capabilities, loading, error, modelStatuses, modelInstallState: install, modelRemoveState: removal } = translation
  const availableSections = {
    search: searchDownloads,
    translation: true,
    audio: voiceDownloads,
    ocr: showOcr,
  }
  const sections = modelSections.filter(section => availableSections[section])
  const [selected, setSelected] = useState<ModelSection>(initialSection ?? sections[0])
  const activeSection = sections.includes(selected) ? selected : sections[0]
  const downloadSize = (model: TranslationModelInfo) =>
    model.downloadBytes ?? modelStatuses[model.id]?.archiveBytes ?? Number.MAX_SAFE_INTEGER
  const models = [...(capabilities?.models ?? [])].sort((a, b) => downloadSize(a) - downloadSize(b))
  const [confirmId, setConfirmId] = useState('')
  const confirmModel = models.find(model => model.id === confirmId &&
    (modelStatuses[model.id]?.installed || modelStatuses[model.id]?.hasStoredFiles))
  if (confirmId && !confirmModel) {
    setConfirmId('')
  }
  const [dismissedRemoval, setDismissedRemoval] = useState<typeof removal.result>(null)
  const confirming = Boolean(confirmModel)
  const cancelButton = useRef<HTMLButtonElement>(null)
  const removeButton = useRef<HTMLButtonElement>(null)
  const section = useRef<HTMLElement>(null)
  const busy = Boolean(loading || translation.startState.checking || install.installingModelId || removal.removingModelId)
  const installActive = !install.result && install.progress?.status !== 'installed' &&
    Boolean(install.installingModelId || install.progress)
  const installError = !installActive && !install.result && !install.progress && install.message

  useLayoutEffect(() => {
    if (confirming) {
      cancelButton.current?.focus()
    } else if (removeButton.current) {
      const target = removeButton.current
      if (target.isConnected && !target.disabled) {
        target.focus()
      } else {
        section.current?.focus()
      }
      removeButton.current = null
    }
  }, [confirming])

  return (
    <AppDialog
      title={t(confirmModel ? 'translation.confirmModelRemove.title' : 'common.manageModels')}
      description={confirmModel && t('translation.confirmModelRemove.description', {
        name: confirmModel.name,
        size: modelSize(modelStatuses[confirmModel.id], locale) || confirmModel.sizeNotes,
      })}
      className="manage-models-dialog"
      showCloseButton={!confirmModel}
      onBack={confirmModel ? undefined : onBack}
      onCancel={confirmModel ? () => setConfirmId('') : onClose}
      actions={confirmModel && <>
        <button type="button" ref={cancelButton} className="app-dialog-cancel" onClick={() => setConfirmId('')}>
          <ModelActionIcon action="cancel" />{t('common.cancel')}
        </button>
        <button type="button" className="app-dialog-danger" disabled={busy || modelStatuses[confirmModel.id]?.installing}
          onClick={() => {
            setConfirmId('')
            void translation.onRemoveTranslationModel(confirmModel.id)
          }}><ModelActionIcon action="remove" />{t('common.removeModel')}</button>
      </>}
    >
      {!confirming && sections.length > 1 && <div className="manage-models-categories" role="group"
        aria-label={t('common.modelCategories.label')}>
        {sections.map(category => <button key={category} type="button"
          aria-pressed={category === activeSection} onClick={() => setSelected(category)}>
          <span aria-hidden="true">{categoryIcons[category]}</span>
          <span>{t(`common.modelCategories.${category}`)}</span>
        </button>)}
      </div>}
      {activeSection === 'search' && searchDownloads}
      {activeSection === 'audio' && voiceDownloads}
      {activeSection === 'ocr' && <section className="manage-models-group" aria-label={t('common.modelCategories.ocr')}>
        <div className="manage-models-row">
          <div className="manage-models-info">
            <strong>Tesseract</strong>
            <small>{t('common.tesseractModelDescription')}</small>
          </div>
        </div>
        {mynaModel && <MynaModelRow model={mynaModel} />}
      </section>}
      <section ref={section} tabIndex={-1} className="manage-models-group" hidden={confirming || activeSection !== 'translation'}
        aria-label={t('translation.models.title')}>
        <h3>{t('translation.models.title')}</h3>
        {loading && !models.length && <p role="status">{t('translation.status.checking')}</p>}
        {error && <div className="translation-alert translation-alert-error" role="alert">
          <span>{error}</span>
          <button type="button" className="translation-retry-btn" disabled={loading}
            onClick={() => {
              void translation.refresh()
            }}><ModelActionIcon action="retry" />{t('common.retry')}</button>
        </div>}
        {((capabilities && !capabilities.available) || (!loading && !error && !models.length)) &&
          <p>{t('translation.status.unavailableReason')}</p>}
        {models.map(model => {
          const status = modelStatuses[model.id]
          const size = modelSize(status, locale) || model.sizeNotes
          const stored = Boolean(status?.installed || status?.hasStoredFiles)
          const active = installActive && (install.installingModelId || install.progress?.modelId) === model.id
          const locked = busy || status?.installing || active
          const available = capabilities?.available && model.available
          const languages = (codes: string[]) => codes.map(code => formatLanguageLabel(code, locale, t)).join(', ')
          return <div key={model.id} className="manage-models-row">
            <div className="manage-models-info">
              <div className="manage-models-heading">
                <strong title={model.notes}>{model.name}</strong>
                {status?.installed && !status.installing &&
                  <ModelSetupStatus installed status={t('translation.models.installed')} />}
              </div>
              <small>{languages(model.sourceLanguages)} → {languages(model.targetLanguages)}{size && ' · ' + size}</small>
              {model.tier === 'experimental' && <small>{t('settings.experimental')}</small>}
              {model.tier === 'compact' && <small>{t('translation.models.smallModelDescription')}</small>}
              {stored && !status?.installed && <small>{t('translation.models.filesStored')}</small>}
            </div>
            <div className="manage-models-actions">
              {!status?.installed && (available || !stored) &&
                <button type="button" className="manage-models-install"
                  aria-label={t('common.download') + ': ' + model.name} disabled={locked || !available}
                  onClick={() => {
                    void translation.onInstallTranslationModel(model.id)
                  }}>
                  <ModelActionIcon action="download" />{t('common.download')}
                </button>}
              {stored && <button type="button" className="manage-models-remove"
                aria-label={t('common.removeModelLabel', { name: model.name })} disabled={locked}
                onClick={event => {
                  removeButton.current = event.currentTarget
                  setConfirmId(model.id)
                }}><ModelActionIcon action="remove" />{t('common.removeModel')}</button>}
            </div>
            {active && <div className="manage-models-progress" role="status">
              <ModelInstallProgress progress={install.progress} locale={locale} t={t} />
            </div>}
          </div>
        })}
        {installError && <div className="translation-alert translation-alert-error" role="alert">
          <strong>{t('translation.status.modelInstallFailed')}</strong><span>{installError}</span>
        </div>}
        {removal.message && (!removal.result || removal.result !== dismissedRemoval) && <div className={'translation-alert' + (!removal.result && !removal.removingModelId ? ' translation-alert-error' : '')}
          role={removal.removingModelId || removal.result ? 'status' : 'alert'}>
          {removal.result ? t('translation.status.modelRemovedMessage', { size: formatDownloadSize(removal.result.bytesFreed, locale) })
            : removal.removingModelId ? t('translation.status.removingModel')
              : <><strong>{t('translation.status.modelRemoveFailed')}</strong><span>{removal.message}</span></>}
          {removal.result && <button type="button" className="translation-alert-dismiss"
            aria-label={t('translation.status.dismissModelRemove')} onClick={() => setDismissedRemoval(removal.result)}>×</button>}
        </div>}
      </section>
    </AppDialog>
  )
}
