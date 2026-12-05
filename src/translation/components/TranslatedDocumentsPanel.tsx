import { ExportIcon, RetryIcon } from '../../components/icons'
import { useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { Panel } from '../../components/Panel/Panel'
import { exportTranslationPair, type TranslatedDocumentInfo, type TranslationDeleteResult } from '../api/nativeTranslation'
import { translationErrorMessage } from '../utils/errors'
import { formatLanguageLabel, savedDraftLabel } from '../utils/presentation'

interface TranslatedDocumentsPanelProps {
  canExport: boolean
  translatedDocuments: TranslatedDocumentInfo[]
  modelNameById: ReadonlyMap<string, string>
  deleteState: TranslationDeleteResult | null
  retryDisabled: (doc: TranslatedDocumentInfo) => boolean
  onRetry: (doc: TranslatedDocumentInfo) => void
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onOpenTranslatedDocument: (url: string) => void | Promise<void>
}

/** Own saved-list presentation only; native deletion and Library refresh stay in the manager. */
export function TranslatedDocumentsPanel({
  canExport,
  translatedDocuments,
  modelNameById,
  retryDisabled,
  onRetry,
  deleteState,
  onDeleteTranslatedDocument,
  onOpenTranslatedDocument,
}: TranslatedDocumentsPanelProps) {
  const { t, i18n } = useTranslation()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const [docsOpen, setDocsOpen] = useState(true)
  const [confirmingDeleteId, setConfirmingDeleteId] = useState('')
  const [exportingId, setExportingId] = useState('')
  const [exportNotice, setExportNotice] = useState<{ title: string; error?: string } | null>(null)

  async function exportDocument(doc: TranslatedDocumentInfo) {
    setExportNotice(null)
    setExportingId(doc.id)
    try {
      if (await exportTranslationPair(doc.id)) setExportNotice({ title: doc.title })
    } catch (error) {
      setExportNotice({ title: doc.title, error: translationErrorMessage(error) })
    } finally {
      setExportingId('')
    }
  }

  // Refresh can remove or rename a row while its dialog is open; never retain a stale document snapshot.
  const confirmingDocument = useMemo(
    () => translatedDocuments.find((doc) => doc.id === confirmingDeleteId) ?? null,
    [confirmingDeleteId, translatedDocuments],
  )
  // Dismissal is local to this list; it must not hide job or model-operation outcomes.
  const [dismissedStatusKeys, setDismissedStatusKeys] = useState<string[]>([])
  const deleteStatusKey = deleteState ? 'delete:' + deleteState.id + ':' + deleteState.message : ''
  const showDeleteStatus = Boolean(deleteState) && !dismissedStatusKeys.includes(deleteStatusKey)
  // Remember the dismissed result by ID and message so other deletion results remain visible.
  const dismissStatus = (key: string) => {
    setDismissedStatusKeys(previous => previous.includes(key) ? previous : [...previous, key])
  }

  return (
    <>
      <Panel
        className="translation-subpanel"
        ariaLabel={t('translation.documents.ariaLabel')}
        title={t('translation.documents.title')}
        meta={t('translation.documents.savedCount', { count: translatedDocuments.length })}
        open={docsOpen}
        onToggle={() => setDocsOpen((value) => !value)}
      >
        {deleteState && showDeleteStatus && (
          <div className={'translation-alert' + (deleteState.deleted ? '' : ' translation-alert-error')} role="status">
            <button
              type="button"
              className="translation-alert-dismiss"
              aria-label={t('translation.status.dismissDelete')}
              onClick={() => dismissStatus(deleteStatusKey)}
            >
              ×
            </button>
            <span className="translation-alert-message">
              {deleteState.deleted
                ? t('translation.status.documentDeleted')
                : deleteState.message}
            </span>
          </div>
        )}
        {exportNotice && (
          <div className={'translation-alert' + (exportNotice.error !== undefined ? ' translation-alert-error' : '')} role="status">
            <button type="button" className="translation-alert-dismiss" aria-label={t('common.close')}
              onClick={() => setExportNotice(null)}>×</button>
            <span className="translation-alert-message">
              {exportNotice.error !== undefined
                ? t('translation.documents.exportFailed', { title: exportNotice.title, detail: exportNotice.error })
                : t('translation.documents.exportSaved', { title: exportNotice.title })}
            </span>
          </div>
        )}
        {translatedDocuments.length > 0 ? (
          <div className="translation-document-list">
            {translatedDocuments.map((doc) => (
              <div key={doc.id} className="translation-document-item">
                <div>
                  <strong>{doc.title}</strong>
                  <span>
                    {formatLanguageLabel(doc.sourceLanguage, locale, t)}
                    {' → '}
                    {formatLanguageLabel(doc.targetLanguage, locale, t)}
                    {modelNameById.has(doc.modelId) && <> · {modelNameById.get(doc.modelId)}</>}
                    {' · '}{savedDraftLabel(doc.retainedOriginals, doc.sourceLanguage, locale, t)}
                  </span>
                  {(doc.retainedOriginals ?? 0) > 0 && doc.retryableOriginals == null && (
                    <small>{t('translation.documents.retryUnavailable')}</small>
                  )}
                </div>
                <div className="translation-document-actions">
                  {(doc.retryableOriginals ?? 0) > 0 && (
                    <button type="button" className="translation-document-view-btn"
                      disabled={retryDisabled(doc)} onClick={() => onRetry(doc)}>
                      <RetryIcon className="translation-action-icon" />
                      {t('translation.documents.retryOriginals', { count: doc.retryableOriginals ?? 0 })}
                    </button>
                  )}
                  <button
                    type="button"
                    className="translation-document-view-btn"
                    aria-label={t('translation.documents.viewLabel', { title: doc.title })}
                    onClick={() => { void onOpenTranslatedDocument(doc.documentUrl) }}
                  >
                    {t('common.view')}
                  </button>
                  {canExport && (
                    <button type="button" className="translation-document-view-btn"
                      disabled={Boolean(exportingId)}
                      aria-label={`${t('translation.documents.exportPair')} — ${doc.title}`}
                      title={t('translation.documents.exportLabel', { title: doc.title })}
                      onClick={() => { void exportDocument(doc) }}>
                      <ExportIcon className="translation-action-icon" />
                      {exportingId === doc.id ? t('tts.audiobooks.exporting') : t('translation.documents.exportPair')}
                    </button>
                  )}
                  <button
                    type="button"
                    className="translation-document-delete-btn"
                    aria-label={t('translation.documents.deleteLabel', { title: doc.title })}
                    onClick={() => setConfirmingDeleteId(doc.id)}
                  >
                    {t('common.delete')}
                  </button>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <p className="translation-section-empty">{t('translation.documents.empty')}</p>
        )}
      </Panel>
      {confirmingDocument && (
        <AppDialog
          title={t('translation.confirmDelete.title')}
          description={t('translation.confirmDelete.description', { title: confirmingDocument.title })}
          onCancel={() => setConfirmingDeleteId('')}
          actions={
            <>
              <button
                type="button"
                className="app-dialog-cancel"
                onClick={() => setConfirmingDeleteId('')}
              >
                {t('translation.confirmDelete.keep')}
              </button>
              <button
                type="button"
                className="app-dialog-danger"
                onClick={() => {
                  setConfirmingDeleteId('')
                  void onDeleteTranslatedDocument(confirmingDocument.id)
                }}
              >
                {t('common.delete')}
              </button>
            </>
          }
        />
      )}
    </>
  )
}
