import { useTranslation } from 'react-i18next'
import {
  useEffect,
  useState,
} from 'react'
import type { AuthorGroup } from '../../hooks/useDocumentFilters'
import {
  isAutoDismissibleTone,
  type LibraryNoticeTone,
  type DocumentImportStatus,
} from '../../hooks/libraryOperationStatus'
import { PDF_OCR_INTERRUPTED } from '../../pdf/ocr/pdfRecognitionJob'
import type { PdfRecognitionHandler } from '../../pdf/ocr/PdfRecognitionStatus'
import { LibraryOperationStatus } from './LibraryOperationStatus'
import type { DocumentInfo } from '../../types/search'
import type {
  UploadedDocumentDeleteBatchResult,
  UploadedLibraryOrganization,
} from '../../uploads/DocumentUploads'
import { isMobileUserAgent } from '../../utils/platform'
import { DocumentsPanel } from '../DocumentsPanel/DocumentsPanel'
import { DocumentInfoDialog } from '../DocumentInfoDialog/DocumentInfoDialog'
import { PasteTextDialog } from '../PasteTextDialog/PasteTextDialog'
import { documentDropAction } from './documentDrop'

interface LibraryTabProps {
  allDocuments: DocumentInfo[]
  audioSavedOnly: boolean
  bookmarkedDocumentUrls: ReadonlySet<string>
  collapsedAuthors: Set<string>
  docFilterLower: string
  documentFilter: string
  documentImport: DocumentImportStatus
  noticeTone: LibraryNoticeTone
  operationBusy: boolean
  documentScannerSupported: boolean
  documentPhotoImportSupported: boolean
  documentOpening: boolean
  documentsLoading: boolean
  groupedDocs: AuthorGroup[]
  libraryOrganization: UploadedLibraryOrganization
  manageEditorOpen: boolean
  onManageEditorOpenChange: (open: boolean) => void
  openingDocumentUrl?: string
  savedAudiobookDocumentUrls: ReadonlySet<string>
  showDocuments: boolean
  onAudioSavedOnlyChange: (enabled: boolean) => void
  onCreateLibraryFolder: (parentId: string | null, name: string) => void | Promise<void>
  onDeleteDocument: (doc: DocumentInfo) => void | Promise<void>
  onDeleteDocuments: (docs: DocumentInfo[]) => Promise<UploadedDocumentDeleteBatchResult | null>
  onDeleteLibraryFolder: (folderId: string) => Promise<UploadedDocumentDeleteBatchResult | null>
  onDismissDocumentImportStatus: () => void
  onManageOcr?: () => void
  onDiscardRecognition: () => Promise<void>
  onNoticePause: (paused: boolean) => void
  onFilterChange: (value: string) => void
  onCancelDocumentBatch: () => void | Promise<void>
  onImportDocumentBatch: () => void | Promise<void>
  onImportDocumentFolder: () => void | Promise<void>
  onImportDocumentPaths: (paths: string[]) => void | Promise<void>
  onImportDocumentPhotos: () => void | Promise<void>
  onImportPastedText: (title: string, text: string) => Promise<void>
  onScanDocument: () => void | Promise<void>
  onMoveLibraryItems: (documentIds: string[], folderIds: string[], folderId: string | null) => void | Promise<void>
  onRecognizeDocument: PdfRecognitionHandler
  onRenameLibraryFolder: (folderId: string, name: string) => void | Promise<void>
  onToggleAuthor: (author: string) => void
  onToggleShow: () => void
  onUpdateDocumentTitle: (documentUrl: string, title: string) => Promise<void>
  onViewAudiobooks: () => void
  onViewDocument: (url: string) => void | Promise<void>
}

export function LibraryTab({
  allDocuments,
  audioSavedOnly,
  bookmarkedDocumentUrls,
  collapsedAuthors,
  docFilterLower,
  documentFilter,
  documentImport,
  noticeTone,
  operationBusy,
  documentScannerSupported,
  documentPhotoImportSupported,
  documentOpening,
  documentsLoading,
  groupedDocs,
  libraryOrganization,
  manageEditorOpen,
  onManageEditorOpenChange,
  openingDocumentUrl,
  savedAudiobookDocumentUrls,
  showDocuments,
  onAudioSavedOnlyChange,
  onCreateLibraryFolder,
  onDeleteDocument,
  onDeleteDocuments,
  onDeleteLibraryFolder,
  onDismissDocumentImportStatus,
  onDiscardRecognition,
  onManageOcr,
  onNoticePause,
  onFilterChange,
  onCancelDocumentBatch,
  onImportDocumentBatch,
  onImportDocumentFolder,
  onImportDocumentPaths,
  onImportDocumentPhotos,
  onImportPastedText,
  onScanDocument,
  onMoveLibraryItems,
  onRecognizeDocument,
  onRenameLibraryFolder,
  onToggleAuthor,
  onToggleShow,
  onUpdateDocumentTitle,
  onViewAudiobooks,
  onViewDocument,
}: LibraryTabProps) {
  const { t } = useTranslation()
  const [infoDocument, setInfoDocument] = useState<DocumentInfo | null>(null)
  const [pasteTextOpen, setPasteTextOpen] = useState(false)
  const [dropActive, setDropActive] = useState(false)
  const showNotice = documentImport.status !== 'idle' || documentImport.libraryRefreshFailed
  const folderImportSupported = !isMobileUserAgent()

  /** Tauri owns filesystem authorization for native drops; React only provides
   * immediate feedback and forwards the already-scoped paths to the batch API. */
  useEffect(() => {
    if (!folderImportSupported || infoDocument || pasteTextOpen || !('__TAURI_INTERNALS__' in window)) {
      setDropActive(false)
      return
    }
    let disposed = false
    let unlisten: (() => void) | undefined
    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) => getCurrentWebview().onDragDropEvent(({ payload }) => {
        const action = documentDropAction(payload, operationBusy)
        setDropActive(action.active)
        if (action.paths) {
          void onImportDocumentPaths(action.paths)
        }
      }))
      .then((stop) => {
        if (disposed) {
          stop()
        } else {
          unlisten = stop
        }
      })
      .catch((error) => console.warn('Unable to listen for document drops:', error))
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [folderImportSupported, infoDocument, onImportDocumentPaths, operationBusy, pasteTextOpen])

  return (
    <section className="tab-panel" role="tabpanel" aria-label={t('library.tabLabel')} data-tab="library">
      <DocumentsPanel
        documentsLoading={documentsLoading}
        showDocuments={showDocuments}
        allDocuments={allDocuments}
        audioSavedOnly={audioSavedOnly}
        bookmarkedDocumentUrls={bookmarkedDocumentUrls}
        documentFilter={documentFilter}
        groupedDocs={groupedDocs}
        docFilterLower={docFilterLower}
        importOptions={[
          {
            id: 'batch',
            label: t('library.import.files'),
            detail: t('library.import.filesDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'batch'
              ? t('library.import.importingBatch')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentBatch,
          },
          {
            id: 'paste',
            label: t('library.import.pasteText'),
            detail: t('library.import.pasteTextDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'paste'
              ? t('library.pasteText.saving')
              : undefined,
            disabled: operationBusy,
            onSelect: () => setPasteTextOpen(true),
          },
          ...(folderImportSupported ? [{
            id: 'folder',
            label: t('library.import.folder'),
            detail: t('library.import.folderDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'folder'
              ? t('library.import.importingFolder')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentFolder,
          }] : []),
          ...(documentScannerSupported ? [{
            id: 'scan',
            label: t('library.import.scanPages'),
            detail: t('library.import.scanPagesDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'scan'
              ? t('library.import.scanningPages')
              : undefined,
            disabled: operationBusy,
            onSelect: onScanDocument,
          }] : []),
          ...(documentPhotoImportSupported ? [{
            id: 'photos',
            label: t('library.import.photos'),
            detail: t('library.import.photosDetail'),
            statusLabel: documentImport.status === 'importing' && documentImport.format === 'photos'
              ? t('library.import.importingPhotos')
              : undefined,
            disabled: operationBusy,
            onSelect: onImportDocumentPhotos,
          }] : []),
        ]}
        importStatuses={showNotice ? [{
          status: noticeTone,
          onPause: isAutoDismissibleTone(noticeTone) ? onNoticePause : undefined,
          message: <>
            <LibraryOperationStatus status={documentImport}
              documents={allDocuments}
              onCancelBatch={onCancelDocumentBatch}
              onReviewPending={onDismissDocumentImportStatus}
              onRecognizeDocument={onRecognizeDocument}
              onDiscard={onDiscardRecognition}
              busy={operationBusy}
              onManageOcr={onManageOcr}
            />
            {documentImport.libraryRefreshFailed && <p>{t('library.status.refreshFailed')}</p>}
          </>,
          manageContext: documentImport.format === 'delete-batch',
          onDismiss: operationBusy || documentImport.message === PDF_OCR_INTERRUPTED ? undefined : onDismissDocumentImportStatus,
        }] : []}
        libraryOperationBusy={operationBusy}
        libraryOrganization={libraryOrganization}
        manageEditorOpen={manageEditorOpen}
        onManageEditorOpenChange={onManageEditorOpenChange}
        documentOpening={documentOpening}
        openingDocumentUrl={openingDocumentUrl}
        savedAudiobookDocumentUrls={savedAudiobookDocumentUrls}
        collapsedAuthors={collapsedAuthors}
        onToggleShow={onToggleShow}
        onFilterChange={onFilterChange}
        onAudioSavedOnlyChange={onAudioSavedOnlyChange}
        onCreateLibraryFolder={onCreateLibraryFolder}
        onDeleteDocument={onDeleteDocument}
        onDeleteDocuments={onDeleteDocuments}
        onDeleteLibraryFolder={onDeleteLibraryFolder}
        onMoveLibraryItems={onMoveLibraryItems}
        onRenameLibraryFolder={onRenameLibraryFolder}
        onToggleAuthor={onToggleAuthor}
        onViewAudiobooks={onViewAudiobooks}
        onViewDocumentInfo={setInfoDocument}
        onViewDocument={onViewDocument}
      />
      {infoDocument && (
        <DocumentInfoDialog
          document={infoDocument}
          onCancel={() => setInfoDocument(null)}
          onSave={async (document, title) => {
            await onUpdateDocumentTitle(document.url, title)
          }}
        />
      )}
      {pasteTextOpen && (
        <PasteTextDialog
          onCancel={() => setPasteTextOpen(false)}
          onSubmit={async (title, text) => {
            await onImportPastedText(title, text)
            setPasteTextOpen(false)
          }}
        />
      )}
      {dropActive && (
        <div className="document-drop-overlay" role="status" aria-live="polite" aria-atomic="true">
          <div className="document-drop-card">
            <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
              <path d="M12 3v12m0 0 4-4m-4 4-4-4M5 19h14" />
            </svg>
            <strong>{t(operationBusy ? 'library.import.dropUnavailable' : 'library.import.dropTitle')}</strong>
            {!operationBusy && <span>{t('library.import.filesDetail')}</span>}
          </div>
        </div>
      )}
    </section>
  )
}
