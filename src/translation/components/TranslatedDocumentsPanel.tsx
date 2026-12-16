import { TrashIcon } from '../../components/TrashIcon/TrashIcon'
import { useId, useMemo, useRef, useState } from 'react'
import { MenuItem } from 'react-aria-components'
import { SavedItemActions } from '../../components/SavedItemActions/SavedItemActions'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import type { TranslatedDocumentInfo } from '../api/nativeTranslation'
import { formatLanguageLabel, savedDraftLabel } from '../utils/presentation'

interface TranslatedDocumentsPanelProps {
  showEmptyHint: boolean
  canExport: boolean
  translatedDocuments: TranslatedDocumentInfo[]
  modelNameById: ReadonlyMap<string, string>
  exportingDocumentId: string
  retryDisabled: (doc: TranslatedDocumentInfo) => boolean
  onRetry: (doc: TranslatedDocumentInfo) => void
  onDeleteTranslatedDocument: (id: string) => Promise<void>
  onExportTranslatedDocument: (doc: TranslatedDocumentInfo) => Promise<void>
  onOpenTranslatedDocument: (url: string) => void | Promise<void>
}

/** Own saved-list presentation only; native operations and Library refresh stay in the manager. */
export function TranslatedDocumentsPanel({
  showEmptyHint,
  canExport,
  translatedDocuments,
  modelNameById,
  retryDisabled,
  onRetry,
  exportingDocumentId,
  onDeleteTranslatedDocument,
  onExportTranslatedDocument,
  onOpenTranslatedDocument,
}: TranslatedDocumentsPanelProps) {
  const { t, i18n } = useTranslation()
  const coverageId = useId()
  const locale = i18n.resolvedLanguage ?? i18n.language
  const [openMenuId, setOpenMenuId] = useState<string | null>(null)
  const menuTriggers = useRef(new Map<string, HTMLButtonElement>())
  const deleteFocus = useRef<HTMLButtonElement | null>(null)
  const [confirmingDeleteId, setConfirmingDeleteId] = useState('')
  function cancelDelete() {
    setConfirmingDeleteId('')
  }

  // Refresh can remove or rename a row while its dialog is open; never retain a stale document snapshot.
  const confirmingDocument = useMemo(
    () => translatedDocuments.find((doc) => doc.id === confirmingDeleteId) ?? null,
    [confirmingDeleteId, translatedDocuments],
  )

  return (
    <>
      {translatedDocuments.length > 0 ? (
        <section className="translation-document-list">
          <h3 className="panel-section-title">{t('common.savedSection')}</h3>
          {translatedDocuments.map((doc) => (
            <div key={doc.id} className={'saved-media-card saved-item-row translation-document-item' + (openMenuId === doc.id ? ' saved-item-menu-open' : '')}>
              <button type="button" className="saved-item-main"
                aria-label={t('translation.documents.viewLabel', { title: doc.title })}
                aria-describedby={`${coverageId}-${doc.id}`}
                onClick={() => { void onOpenTranslatedDocument(doc.documentUrl) }}>
                <bdi className="media-item-title">{doc.title}</bdi>
                <span className="media-item-meta" dir="auto">
                  <span aria-hidden="true">🌐 </span>
                  {formatLanguageLabel(doc.sourceLanguage, locale, t)}
                  {' → '}
                  {formatLanguageLabel(doc.targetLanguage, locale, t)}
                  {modelNameById.has(doc.modelId) && <> · <span aria-hidden="true">🤖 </span>{modelNameById.get(doc.modelId)}</>}
                </span>
                <span className="media-item-meta translation-document-coverage" id={`${coverageId}-${doc.id}`} dir="auto">
                  {savedDraftLabel(doc.retainedOriginals, doc.sourceLanguage, locale, t)}
                </span>
                {(doc.retainedOriginals ?? 0) > 0 && doc.retryableOriginals == null && (
                  <small>{t('translation.documents.retryUnavailable')}</small>
                )}
              </button>
              <SavedItemActions
                label={t('common.moreActions')}
                open={openMenuId === doc.id}
                onOpenChange={open => setOpenMenuId(open ? doc.id : null)}
                triggerRef={node => {
                  if (node) menuTriggers.current.set(doc.id, node)
                  else menuTriggers.current.delete(doc.id)
                }}
              >
                {(doc.retryableOriginals ?? 0) > 0 && (
                  <MenuItem id="retry" className="saved-item-actions-option"
                    isDisabled={retryDisabled(doc)} onAction={() => onRetry(doc)}>
                    <span>{t('translation.documents.retryOriginals', { count: doc.retryableOriginals ?? 0 })}</span>
                    <small slot="description">{t('translation.documents.retryOriginalsHint')}</small>
                  </MenuItem>
                )}
                {canExport && (
                  <MenuItem id="export" className="saved-item-actions-option" isDisabled={Boolean(exportingDocumentId)}
                    aria-label={t('translation.documents.exportLabel', { title: doc.title })}
                    textValue={t('translation.documents.exportPair')}
                    onAction={() => { void onExportTranslatedDocument(doc) }}>
                    <span>{t(exportingDocumentId === doc.id ? 'common.exporting' : 'translation.documents.exportPair')}</span>
                    <small slot="description">{t('translation.documents.exportPairDescription')}{' · '}<code>.zip</code></small>
                  </MenuItem>
                )}
                <MenuItem id="delete" className="saved-item-actions-option saved-item-actions-option-danger"
                  aria-label={t('translation.documents.deleteLabel', { title: doc.title })}
                  textValue={t('common.delete')}
                  onAction={() => {
                    deleteFocus.current = menuTriggers.current.get(doc.id) ?? null
                    setConfirmingDeleteId(doc.id)
                  }}>
                  <TrashIcon className="saved-item-actions-option-icon" />
                  <span>{t('common.delete')}</span>
                </MenuItem>
              </SavedItemActions>
            </div>
          ))}
        </section>
      ) : (
        <div className="saved-media-empty">
          <h2>{t('translation.documents.empty')}</h2>
          {showEmptyHint && <p>{t('translation.workbench.noDocument')}</p>}
        </div>
      )}
      {confirmingDocument && (
        <AppDialog
          title={t('translation.confirmDelete.title')}
          description={t('translation.confirmDelete.description', { title: confirmingDocument.title })}
          fallbackFocusRef={deleteFocus}
          onCancel={cancelDelete}
          actions={
            <>
              <button
                type="button"
                className="app-dialog-cancel"
                onClick={cancelDelete}
              >
                {t('common.cancel')}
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
