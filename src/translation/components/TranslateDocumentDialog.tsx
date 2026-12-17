import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { PasteTextField } from '../../components/PasteTextDialog/PasteTextDialog'
import { useTranslationHardware } from '../hooks/useTranslationHardware'
import type { useTranslationManager } from '../hooks/useTranslationManager'
import { useTranslationModelChoice } from '../hooks/useTranslationModelChoice'
import { formatLanguageLabel } from '../utils/presentation'
import './TranslationPanel.css'

export interface TranslationSeedDocument {
  title: string
  url: string
  language?: string
}

type TranslationInput = { document: TranslationSeedDocument; onImportText?: never } | {
  document?: never
  onImportText: (title: string, text: string) => Promise<TranslationSeedDocument>
}

export function TranslateDocumentDialog({ document, onImportText, translation, suspended, onManageModels, onViewProgress, onViewSavedDraft, onClose }: TranslationInput & {
  translation: Pick<ReturnType<typeof useTranslationManager>,
    'capabilities' | 'checkpoints' | 'error' | 'loading' | 'modelStatuses' |
    'modelInstallState' | 'modelRemoveState' | 'startState' | 'onStartTranslationPreflight' | 'translatedDocuments'>
  suspended: boolean
  onManageModels: () => void
  onViewProgress: () => void
  onViewSavedDraft: (url: string) => void
  onClose: () => void
}) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const sourceId = useId()
  const [sourceChoice, setSourceChoice] = useState<string | null>(null)
  const [targetChoice, setTargetChoice] = useState('en')
  const [text, setText] = useState('')
  const [importing, setImporting] = useState(false)
  const [importError, setImportError] = useState('')
  const [pastedDocument, setPastedDocument] = useState<TranslationSeedDocument>()
  const { capabilities, checkpoints, modelStatuses, loading } = translation
  const { selectedModel } = useTranslationModelChoice(capabilities, modelStatuses)
  const hardware = useTranslationHardware(Boolean(selectedModel) && !suspended)
  if (suspended) return null

  const formatLanguage = (code: string) => formatLanguageLabel(code, locale, t)
  const sourceLanguages = selectedModel?.sourceLanguages ?? []
  const targetLanguages = selectedModel?.targetLanguages ?? []
  const declaredLanguage = document?.language?.trim().toLowerCase().split('-')[0]
  const source = sourceLanguages.find(language => language === (sourceChoice ?? declaredLanguage)) ?? ''
  const target = targetLanguages.includes(targetChoice) ? targetChoice : targetLanguages[0]
  const qualityMode = selectedModel?.defaultQualityMode ?? capabilities?.defaultQualityMode ?? 'balanced'
  const modelStatus = selectedModel && modelStatuses[selectedModel.id]
  const installed = modelStatus?.installed && !modelStatus.installing
  const busy = Boolean(translation.modelInstallState.installingModelId || translation.modelRemoveState.removingModelId)
  const active = translation.startState.checking
  const findCheckpoint = (url: string | undefined) => checkpoints.find(({ request }) =>
    !request.retryVariantId && request.documentUrl === url && request.modelId === selectedModel?.id &&
    request.sourceLanguage === source && request.targetLanguage === target && request.qualityMode === qualityMode)
  const findDraft = (url: string | undefined) => translation.translatedDocuments.find(item =>
    item.sourceDocumentUrl === url && item.modelId === selectedModel?.id &&
    item.sourceLanguage === source && item.targetLanguage === target && item.qualityMode === qualityMode)
  const documentUrl = (document ?? pastedDocument)?.url
  const saved = findCheckpoint(documentUrl)
  const draft = findDraft(documentUrl)
  const canStart = Boolean(source && target && selectedModel && installed &&
    !saved && !draft && !active && !busy && !loading && !hardware.loading &&
    !importing && (document || text.trim()))
  const status = active ? t('translation.status.translationInProgress')
    : saved ? t('translation.recovery.progress', { completed: saved.completed, total: saved.total })
      : loading ? t('translation.status.checking')
        : translation.error || (!selectedModel ? t('translation.status.unavailableReason')
          : !installed ? t(modelStatus?.installing ? 'translation.status.downloadingModel' : 'translation.errors.modelNotInstalled')
            : hardware.loading ? t('translation.hardware.checking') : '')

  return <AppDialog
    title={t(onImportText ? 'translation.request.textTitle' : 'translation.request.title')}
    description={t(onImportText ? 'translation.request.textDescription' : 'translation.request.description')}
    onCancel={() => { if (!importing) onClose() }}
    onSubmit={async event => {
      event.preventDefault()
      if (!canStart || !selectedModel || !target) return
      let input = document
      if (onImportText) {
        setImporting(true)
        setImportError('')
        try {
          input = await onImportText(t('library.pasteText.defaultTitle'), text)
        } catch (error) {
          setImportError(error instanceof Error ? error.message : String(error))
          return
        } finally {
          setImporting(false)
        }
        // The text importer reuses an identical source, so offer any existing result or checkpoint.
        if (findDraft(input.url) || findCheckpoint(input.url)) {
          setPastedDocument(input)
          return
        }
      }
      if (!input) return
      onClose()
      void translation.onStartTranslationPreflight({
        documentUrl: input.url,
        modelId: selectedModel.id,
        sourceLanguage: source,
        targetLanguage: target,
        qualityMode,
        hardwareAcceleration: hardware.hardwareAcceleration,
        twoPassages: hardware.twoPassages,
      }, input.title)
    }}
    actions={<>
      <button type="button" className="app-dialog-cancel" disabled={importing} onClick={onClose}>{t('common.cancel')}</button>
      {active || saved
        ? <button type="button" className="app-dialog-submit" onClick={onViewProgress}>{t('translation.request.viewProgress')}</button>
        : draft
          ? <button type="button" className="app-dialog-submit" onClick={() => {
            onClose()
            onViewSavedDraft(draft.documentUrl)
          }}>{t('translation.request.viewSavedDraft')}</button>
          : <button type="submit" className="app-dialog-submit" disabled={!canStart}>
            {importing ? t('library.pasteText.saving')
              : target && onImportText ? t('translation.request.textStart', { language: formatLanguage(target) })
                : t('translation.request.start')}
          </button>}
    </>}
  >
    {onImportText && <PasteTextField value={text} disabled={importing} onChange={value => {
      setText(value)
      setPastedDocument(undefined)
      setImportError('')
    }} />}
    <dl className="app-dialog-details">
      {document && <div className="app-dialog-detail-row">
        <dt>{t('translation.workbench.document')}</dt>
        <dd dir="auto">{document.title}</dd>
      </div>}
      {sourceLanguages.length > 0 && <>
        <div className="app-dialog-detail-row">
          <dt><label htmlFor={sourceId}>{t('translation.request.from')}</label></dt>
          <dd>
            <select id={sourceId} className="model-setup-select" required disabled={importing} value={source} onChange={event => setSourceChoice(event.target.value)}>
              <option value="" disabled>{t('translation.request.chooseSource')}</option>
              {sourceLanguages.map(language => <option key={language} value={language}>{formatLanguage(language)}</option>)}
            </select>
          </dd>
        </div>
        {target && <div className="app-dialog-detail-row">
          <dt>{targetLanguages.length > 1 ? <label htmlFor={sourceId + '-target'}>{t('translation.request.to')}</label> : t('translation.request.to')}</dt>
          <dd>{targetLanguages.length > 1
            ? <select id={sourceId + '-target'} className="model-setup-select" disabled={importing} value={target} onChange={event => setTargetChoice(event.target.value)}>
              {targetLanguages.map(language => <option key={language} value={language}>{formatLanguage(language)}</option>)}
            </select>
            : formatLanguage(target)}
          </dd>
        </div>}
      </>}
      {selectedModel && <div className="app-dialog-detail-row">
        <dt>{t('translation.models.model')}</dt>
        <dd dir="auto">{selectedModel.name}</dd>
      </div>}
    </dl>
    {importError && <p className="app-dialog-error" role="alert" dir="auto">{importError}</p>}
    {status && <p role="status">{status}</p>}
    {selectedModel && !installed && <button type="button" className="app-dialog-cancel translation-request-manage" onClick={onManageModels}>
      {t('common.manageModels')}
    </button>}
  </AppDialog>
}
