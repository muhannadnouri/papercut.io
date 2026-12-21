import { useCallback } from 'react'
import { useTranslation } from 'react-i18next'
import { useAppConfirmation } from '../components/AppDialog/useAppConfirmation'
import type { DocumentInfo } from '../types/search'
import { clearPhraseFetchCache } from '../utils/phraseSearch'
import type { useUploadedLibrary } from './useUploadedLibrary'

/**
 * The library owns persistence. This hook coordinates the reader and search UI
 * after a mutation succeeds. Batch operations can succeed for only some URLs,
 * so cleanup must follow the returned list even when the user selected more.
 */
export function useLibraryDocumentActions({
  library,
  selectedDoc,
  handleViewDocument,
  handleCloseDocument,
  handleManageAudiobookSave,
  setShowDocuments,
  removeFilter,
  removeResultsForUrls,
  savedAudiobookDocumentUrls,
}: {
  library: ReturnType<typeof useUploadedLibrary>
  selectedDoc: string | null
  handleViewDocument: (url: string) => Promise<unknown>
  handleCloseDocument: () => void
  handleManageAudiobookSave: () => void
  setShowDocuments: (show: boolean) => void
  removeFilter: (url: string) => void
  removeResultsForUrls: (urls: ReadonlySet<string>) => void
  savedAudiobookDocumentUrls: ReadonlySet<string>
}) {
  const { t } = useTranslation()
  const {
    importDocumentBatch,
    importDocumentPaths,
    importDocumentFolder,
    importPastedText,
    deleteDocument: deleteUploadedLibraryDocument,
    deleteDocuments: deleteUploadedLibraryDocuments,
    deleteLibraryFolder,
  } = library
  const { confirm: confirmDocumentAction, dialog: documentConfirmationDialog } = useAppConfirmation()
  /** Remove every successfully deleted URL from transient search and scope
   * state whether deletion began from document selection or a folder subtree. */
  const clearDeleted = useCallback((urls: string[]) => {
    const deletedUrls = new Set(urls)
    for (const url of deletedUrls) {
      clearPhraseFetchCache(url)
      removeFilter(url)
    }
    removeResultsForUrls(deletedUrls)
    if (selectedDoc && deletedUrls.has(selectedDoc)) {
      handleCloseDocument()
    }
  }, [handleCloseDocument, removeFilter, removeResultsForUrls, selectedDoc])

  /**
   * Picker, drop and Open With share the single-HTML shortcut. Use the number
   * selected as well as the success count so a partial batch stays in the Library.
   */
  const finishDocumentFileImport = useCallback(async (result: Awaited<ReturnType<typeof importDocumentBatch>>) => {
    if (!result?.imported.length) {
      return
    }
    setShowDocuments(true)
    const singleImport = result.selected === 1 && result.imported.length === 1
    if (singleImport && result.imported[0].sourceKind === 'html') {
      await handleViewDocument(result.imported[0].url)
    }
  }, [handleViewDocument, setShowDocuments])

  const handleImportDocumentBatch = useCallback(async () => {
    await finishDocumentFileImport(await importDocumentBatch())
  }, [finishDocumentFileImport, importDocumentBatch])

  const handleImportDocumentPaths = useCallback(async (paths: string[]) => {
    await finishDocumentFileImport(await importDocumentPaths(paths))
  }, [finishDocumentFileImport, importDocumentPaths])

  const handleImportDocumentFolder = useCallback(async () => {
    const result = await importDocumentFolder()
    if (result?.imported.length) {
      setShowDocuments(true)
    }
  }, [importDocumentFolder, setShowDocuments])

  const handleImportPastedText = useCallback(async (title: string, text: string) => {
    const document = await importPastedText(title, text)
    setShowDocuments(true)
    await handleViewDocument(document.url)
  }, [handleViewDocument, importPastedText, setShowDocuments])

  const handleDeleteUploadedDocument = useCallback(async (doc: DocumentInfo) => {
    if (doc.source !== 'upload') {
      return
    }
    if (savedAudiobookDocumentUrls.has(doc.url)) {
      const viewAudiobooks = await confirmDocumentAction({
        title: t('library.savedAudioDependency.title'),
        description: t('library.savedAudioDependency.description'),
        confirmLabel: t('library.savedAudioDependency.viewAudiobooks'),
      })
      if (viewAudiobooks) {
        handleManageAudiobookSave()
      }
      return
    }

    const confirmed = await confirmDocumentAction({
      title: t('library.confirmDeleteDocument.title'),
      description: t('library.confirmDeleteDocument.description'),
      details: [{
        label: t('library.confirmDeleteDocument.documentTitle'),
        value: <bdi>{doc.title}</bdi>,
      }],
      confirmLabel: t('library.confirmDeleteDocument.confirm'),
      tone: 'danger',
    })
    if (!confirmed) {
      return
    }

    const deleted = await deleteUploadedLibraryDocument(doc)
    if (!deleted) {
      return
    }
    clearDeleted([doc.url])
  }, [confirmDocumentAction, deleteUploadedLibraryDocument, clearDeleted, handleManageAudiobookSave, savedAudiobookDocumentUrls, t])

  const handleDeleteUploadedDocuments = useCallback(async (docs: DocumentInfo[]) => {
    const result = await deleteUploadedLibraryDocuments(docs)
    if (!result) {
      return null
    }
    clearDeleted(result.deleted.map(document => document.url))
    return result
  }, [clearDeleted, deleteUploadedLibraryDocuments])

  const handleDeleteUploadedLibraryFolder = useCallback(async (folderId: string) => {
    const result = await deleteLibraryFolder(folderId)
    if (!result) {
      return null
    }
    clearDeleted(result.deleted.map(document => document.url))
    return result
  }, [clearDeleted, deleteLibraryFolder])

  return {
    finishDocumentFileImport,
    handleImportDocumentBatch,
    handleImportDocumentPaths,
    handleImportDocumentFolder,
    handleImportPastedText,
    handleDeleteUploadedDocument,
    handleDeleteUploadedDocuments,
    handleDeleteUploadedLibraryFolder,
    documentConfirmationDialog,
  }
}
