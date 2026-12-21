import {
  useState,
  useEffect,
  useCallback,
  useMemo,
  useRef,
} from 'react'
import { useTranslation } from 'react-i18next'
import { isTauri } from '@tauri-apps/api/core'
import './App.css'
import {
  type ActionNoticeState,
  useActionNotice,
} from './hooks/useActionNotice'
import { usePagefind } from './hooks/usePagefind'
import { useSearch } from './hooks/useSearch'
import { semanticSearchStatus } from './search-semantic/semanticSearchStatus'
import { useSemanticSearch } from './search-semantic/useSemanticSearch'
import { useConceptualSearch } from './search-semantic/useConceptualSearch'
import { AppHeader } from './components/AppHeader/AppHeader'
import {
  SearchTab,
  type SearchResultView,
} from './components/SearchTab/SearchTab'
import { LibraryTab } from './components/LibraryTab/LibraryTab'
import { useDocumentScanner } from './document-scanner/useDocumentScanner'
import { ScanSetupDialog } from './document-scanner/ScanSetupDialog'
import type { DocumentScanSetup } from './document-scanner/documentScanner'
import { PdfRecognitionPrompt } from './pdf/ocr/PdfRecognitionPrompt'
import { useMynaModel } from './pdf/ocr/useMynaModel'
import { AudiobooksTab } from './components/AudiobooksTab/AudiobooksTab'
import type { ReaderDocument } from './viewers/types'
import { DocumentViewer } from './components/DocumentViewer/DocumentViewer'
import {
  TabNav,
  type AppTab,
} from './components/TabNav/TabNav'
import { VoiceDownloads } from './tts/components/VoiceDownloads'
import { SearchModelDownloads } from './components/AppSettings/SearchModelSetup'
import { ManageModelsDialog } from './components/ManageModelsDialog'
import { AppSettings } from './components/AppSettings/AppSettings'
import { TranslationPanel } from './translation/components/TranslationPanel'
import { TranslateDocumentControl } from './translation/components/TranslateDocumentControl'
import { TranslateDocumentDialog, type TranslationSeedDocument } from './translation/components/TranslateDocumentDialog'
import { translationModelName } from './translation/api/nativeTranslation'
import { savedDraftLabel, supportsTranslation } from './translation/utils/presentation'
import { useTranslationManager } from './translation/hooks/useTranslationManager'
import { useAppConfirmation } from './components/AppDialog/useAppConfirmation'
import { useDocumentFilters } from './hooks/useDocumentFilters'
import { useDocumentViewerState } from './hooks/useDocumentViewerState'
import { useTheme } from './hooks/useTheme'
import { useBookmarkedDocumentUrls } from './hooks/useReaderBookmark'
import {
  LIBRARY_OPERATION_IN_PROGRESS,
  useUploadedLibrary,
} from './hooks/useUploadedLibrary'
import { useOpenDocumentRequests } from './hooks/useOpenDocumentRequests'
import type {
  DocumentInfo,
  SearchMode,
  SearchOpenTarget,
} from './types/search'
import { clearPhraseFetchCache } from './utils/phraseSearch'
import {
  isDebugEnabled,
  setDebugEnabled,
} from './utils/debugFlags'
import { AudioControls } from './tts/components/AudioControls'
import { AudioSetupDialog } from './tts/components/AudioSetupDialog'
import { TtsDiagnosticsPanel } from './tts/components/TtsDiagnosticsPanel'
import { getImportedAudiobookSource } from './tts/api/nativeTts'
import {
  getUserUploads,
  isUserUploadUrl,
  type UserUploadDocument,
} from './tts/storage/UserUploads'
import { usePlayAnywhereReader } from './tts/playAnywhere/usePlayAnywhereReader'
import { ReaderPassageAction } from './tts/playAnywhere/ReaderPassageAction'
import { useAudiobookManager } from './tts/hooks/useAudiobookManager'
import {
  getUploadedDocumentSource,
  getUploadedReaderDocument,
  isUploadedHtmlDocumentUrl,
  isUploadedPdfDocumentUrl,
  type UploadedDocumentDeleteBatchResult,
} from './uploads/DocumentUploads'

function isBundledDocumentUrl(url: string): boolean {
  try {
    const candidate = new URL(url, window.location.href)
    const current = new URL(window.location.href)
    return url.startsWith('/documents/') &&
      candidate.protocol === current.protocol &&
      candidate.host === current.host &&
      candidate.pathname.startsWith('/documents/')
  } catch {
    return false
  }
}

/** PDFs load their own bytes. Only bundled, same-origin document URLs may reach fetch. */
async function loadOtherDocumentHtml(url: string): Promise<string> {
  if (isUploadedPdfDocumentUrl(url)) {
    return ''
  }
  if (isUserUploadUrl(url)) {
    return getImportedAudiobookSource(url)
  }
  if (!isBundledDocumentUrl(url)) {
    throw new Error('Unsupported document URL')
  }

  const response = await fetch(url)
  if (!response.ok) {
    throw new Error('Failed to load document')
  }
  return response.text()
}

/** Search and audiobook generation need source text and can skip the EPUB sidecar read. */
function loadHtmlDocument(url: string): Promise<string> {
  return isUploadedHtmlDocumentUrl(url) ? getUploadedDocumentSource(url) : loadOtherDocumentHtml(url)
}

/** Uploaded EPUBs have HTML reader URLs. Rust knows which of those uploads have an outline. */
async function loadReaderDocument(url: string): Promise<ReaderDocument> {
  if (isUploadedHtmlDocumentUrl(url)) {
    return getUploadedReaderDocument(url)
  }
  return {
    html: await loadOtherDocumentHtml(url),
    outline: [],
  }
}

function App() {
  const { t, i18n } = useTranslation()
  const theme = useTheme()
  const bookmarkedDocumentUrls = useBookmarkedDocumentUrls()
  const documentScanner = useDocumentScanner()
  const [activeTab, setActiveTab] = useState<AppTab>('library')
  const readerContainerRef = useRef<HTMLDivElement>(null)
  const [translationSeedDocument, setTranslationSeedDocument] =
    useState<TranslationSeedDocument | null>(null)
  const [translateTextOpen, setTranslateTextOpen] = useState(false)
  const [manageEditorOpen, setManageEditorOpen] = useState(false)
  const [searchMode, setSearchMode] = useState<SearchMode>('all')
  const [searchResultView, setSearchResultView] = useState<SearchResultView>('keyword')
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [modelsOrigin, setModelsOrigin] = useState<'settings' | 'search' | 'translation' | 'reader-translation' | 'text-translation' | 'audio' | 'ocr' | null>(null)
  const [reopenSetupRequest, setReopenSetupRequest] = useState(0)
  const [searchSettingsOpen, setSearchSettingsOpen] = useState(false)
  const [userUploads, setUserUploads] = useState<UserUploadDocument[]>(() => getUserUploads())
  const [ttsDiagnosticsEnabled, setTtsDiagnosticsEnabled] = useState(() => isDebugEnabled())
  const [scanSetupSource, setScanSetupSource] = useState<'camera' | 'photos' | null>(null)
  const [reopenAudioSetupRequest, setReopenAudioSetupRequest] = useState(0)
  const [readerAudioSetupOpen, setReaderAudioSetupOpen] = useState(false)
  const { pagefindRef, pagefindReady, allDocuments, documentsLoading } = usePagefind()
  const { confirm: confirmDocumentAction, dialog: documentConfirmationDialog } = useAppConfirmation()
  const {
    cancelDocumentBatch,
    createLibraryFolder,
    deleteDocument: deleteUploadedLibraryDocument,
    deleteDocuments: deleteUploadedLibraryDocuments,
    deleteLibraryFolder,
    dismissDocumentImportStatus,
    documentImport,
    importDocumentBatch,
    importDocumentFolder,
    importDocumentPaths,
    importDocumentPhotos,
    importPastedText,
    isOperationInProgress: isLibraryOperationBusy,
    scanDocument,
    moveLibraryItems,
    operationInProgress: libraryOperationBusy,
    refreshUploadedLibrary,
    recognizeDocumentText,
    renameLibraryFolder,
    uploadedDocuments,
    uploadedLibraryOrganization,
    updateDocumentTitle,
  } = useUploadedLibrary()
  const semanticSearch = useSemanticSearch(uploadedDocuments)

  const handleUserUploadsChanged = useCallback(() => {
    setUserUploads(getUserUploads())
  }, [])

  const handleTtsDiagnosticsChange = useCallback((enabled: boolean) => {
    setDebugEnabled(enabled)
    setTtsDiagnosticsEnabled(enabled)
  }, [])

  const {
    clearSelectedDocument,
    completeRestoringDocument,
    docContent,
    docOutline,
    documentLoad,
    documentOpening,
    openDocument,
    restoreBookmark,
    searchOpenTarget,
    selectedDoc,
  } = useDocumentViewerState({
    activeTab,
    documentsLoading,
    loadReaderDocument,
  })

  const audiobook = useAudiobookManager({
    allDocuments,
    docContent,
    loadHtmlDocument,
    selectedDoc,
    uploadedDocuments,
    userUploads,
    onClearDocument: clearSelectedDocument,
    onUserUploadsChanged: handleUserUploadsChanged,
    onUploadedDocumentsChanged: refreshUploadedLibrary,
  })
  const {
    audioControlsProps,
    audioSetupProps,
    audiobookActionBusy,
    audiobookActionMessage,
    audiobookImport,
    audiobookNotice,
    dismissAudiobookNotice,
    audioSavedOnly,
    closeDocumentAudio,
    audiobooksPanelProps,
    hasFloatingAudioControls,
    importAudiobook: importAudiobookBundle,
    includeDocumentInList,
    openSavedAudiobook,
    prepareDocumentOpen,
    refreshSavedAudiobooks,
    savedAudiobookDocumentUrls,
    setAudioSavedOnly,
    ttsHighlight,
  } = audiobook

  const readerPlayback = usePlayAnywhereReader({
    documentUrl: selectedDoc,
    active: hasFloatingAudioControls || audioControlsProps.ttsState.currentChunkIndex !== null,
    playFromHere: audiobook.playFromHere,
    playFromBeginning: audiobook.playFromBeginning,
    commandSignal: audiobook.commandSignal,
  })

  const libraryDocuments = useMemo<DocumentInfo[]>(() => [
    ...allDocuments.map((doc) => ({
      ...doc,
      format: 'html',
      source: 'bundled' as const,
    })),
    ...uploadedDocuments.map((upload) => ({
      title: upload.title,
      url: upload.url,
      uploadId: upload.id,
      originalFileName: upload.originalFileName,
      format: upload.format,
      source: 'upload' as const,
      importedAtMs: upload.importedAtMs,
      bytes: upload.bytes,
      sections: upload.sections,
      coverMediaType: upload.coverMediaType,
      textStatus: upload.textStatus,
      ocrGeneration: upload.ocrGeneration,
    })),
    ...userUploads.map((upload) => ({
      title: upload.title,
      url: upload.url,
      format: 'html',
      source: 'audiobook-upload' as const,
    })),
  ], [allDocuments, uploadedDocuments, userUploads])

  const searchFilters = useDocumentFilters(libraryDocuments)
  const libraryFilters = useDocumentFilters(libraryDocuments, { includeDocument: includeDocumentInList })

  const {
    selectedFilters,
    scopeMode: searchScopeMode,
    scopeUrls: searchScopeUrls,
    scopeActive: searchScopeActive,
    documentFilter: searchDocumentFilter,
    collapsedAuthors: searchCollapsedAuthors,
    groupedDocs: searchGroupedDocs,
    docFilterLower: searchDocFilterLower,
    filterTitleByUrl: searchFilterTitleByUrl,
    toggleFilter,
    clearFilters,
    removeFilter,
    toggleAuthor: toggleSearchAuthor,
    toggleAllInGroup,
    setDocumentFilter: setSearchDocumentFilter,
    setScopeMode: setSearchScopeMode,
  } = searchFilters

  const searchableDocumentCount = useMemo(() => {
    const urls = new Set([
      ...(searchMode === 'all' ? allDocuments.map((document) => document.url) : []),
      ...uploadedDocuments
        .filter((document) => document.textStatus === 'ready' || document.textStatus === 'recognition-available')
        .map((document) => document.url),
    ])
    if (!searchScopeActive) {
      return urls.size
    }
    return Array.from(searchScopeUrls).filter((url) => urls.has(url)).length
  }, [allDocuments, searchMode, searchScopeActive, searchScopeUrls, uploadedDocuments])

  const {
    query,
    results,
    loading,
    queryError,
    searchFailed,
    searchPhase,
    submittedQuery,
    searchRequest,
    submittedSearch,
    lastSearchInfo,
    handleSearch,
    rerunSearch,
    submitSearch,
    removeResultsForUrl,
  } = useSearch(pagefindRef, {
    mode: searchMode,
    loadDocumentSource: loadHtmlDocument,
    scopeUrls: searchScopeUrls,
    scopeActive: searchScopeActive,
  })

  const conceptualResults = useConceptualSearch({
    semantic: semanticSearch,
    submittedSearch,
    library: uploadedDocuments,
  })

  const handleTranslationDocumentLibraryChanged = useCallback(async (changedDocumentUrl?: string) => {
    await refreshUploadedLibrary()
    if (!changedDocumentUrl) return
    removeResultsForUrl(changedDocumentUrl)
    clearPhraseFetchCache(changedDocumentUrl)
    removeFilter(changedDocumentUrl)
  }, [refreshUploadedLibrary, removeFilter, removeResultsForUrl])

  const translation = useTranslationManager({
    enabled: activeTab === 'translation' || translationSeedDocument?.url === selectedDoc || modelsOrigin !== null,
    readerUrl: selectedDoc,
    onDocumentLibraryChanged: handleTranslationDocumentLibraryChanged,
  })
  const { refresh: refreshTranslations } = translation

  const mynaModel = useMynaModel(isTauri())
  const manageModelsDialog = modelsOrigin && (
    <ManageModelsDialog
      translation={translation}
      initialSection={modelsOrigin === 'settings' ? undefined
        : modelsOrigin === 'reader-translation' || modelsOrigin === 'text-translation' ? 'translation' : modelsOrigin}
      searchDownloads={isTauri() && <SearchModelDownloads semantic={semanticSearch} />}
      voiceDownloads={isTauri() && <VoiceDownloads {...audiobook.voiceDownloadsProps} contextModelId={modelsOrigin === 'audio' ? audioSetupProps.modelId : undefined} />}
      showOcr={isTauri()}
      mynaModel={mynaModel}
      onClose={() => setModelsOrigin(null)}
      onBack={() => {
        switch (modelsOrigin) {
          case 'search':
            setSettingsOpen(true)
            setSearchSettingsOpen(true)
            break
          case 'settings':
            setSettingsOpen(true)
            break
          case 'audio':
            if (selectedDoc) {
              setReaderAudioSetupOpen(true)
            } else {
              setReopenAudioSetupRequest(value => value + 1)
            }
            break
          case 'translation':
            setReopenSetupRequest(value => value + 1)
            break
        }
        setModelsOrigin(null)
      }}
    />
  )

  const [exportUrl, setExportUrl] = useState<string>()
  const pdfNotice = useActionNotice()
  const previousJob = useRef(documentImport)
  const { showNotice: showPdfNotice } = pdfNotice
  useEffect(() => {
    const previous = previousJob.current
    previousJob.current = documentImport
    if (previous.status !== 'recognizing' || documentImport.status !== 'recognized' ||
        !selectedDoc || documentImport.documentUrl !== selectedDoc || exportUrl === selectedDoc) {
      return
    }
    const issues = documentImport.recognitionIssues
    const count = (issues?.failedPages.length ?? 0) + (issues?.unrecognizedPages.length ?? 0) +
      (issues?.lowConfidencePages.length ?? 0)
    showPdfNotice({
      status: issues?.failedPages.length ? 'error' : 'success',
      message: count
        ? [t(issues?.failedPages.length ? 'reader.pdf.incomplete' : 'reader.pdf.finished'),
          t('library.status.recognitionPagesToReview', { count })].join(' ')
        : t('reader.pdf.recognitionComplete'),
    })
  }, [documentImport, selectedDoc, exportUrl, showPdfNotice, t])
  const notice = pdfNotice.noticeState ?? audiobookNotice ?? translation.actionNotice ?? (translation.showModelInstalledNotice ? {
    status: 'success' as const,
    message: t('translation.status.modelInstalledMessage'),
  } : null)
  const actionNotice = notice && <ActionNotice
    notice={notice}
    dismissLabel={pdfNotice.noticeState ? t('common.close')
      : audiobookNotice ? t('tts.audiobooks.dismissNotice')
        : translation.actionNotice ? t('common.close') : t('translation.status.dismissModelInstall')}
    onDismiss={pdfNotice.noticeState ? pdfNotice.dismissNotice
      : audiobookNotice ? dismissAudiobookNotice
        : translation.actionNotice ? translation.dismissActionNotice : translation.dismissModelInstalledNotice}
  />

  useEffect(() => {
    rerunSearch()
  }, [rerunSearch])

  const {
    showDocuments,
    documentFilter: libraryDocumentFilter,
    collapsedAuthors: libraryCollapsedAuthors,
    groupedDocs: libraryGroupedDocs,
    docFilterLower: libraryDocFilterLower,
    toggleAuthor: toggleLibraryAuthor,
    setShowDocuments,
    setDocumentFilter: setLibraryDocumentFilter,
  } = libraryFilters

  const handleViewDocument = useCallback((url: string, target?: SearchOpenTarget, options?: { restoreBookmark?: boolean }) => {
    return openDocument(url, target, options, prepareDocumentOpen)
  }, [openDocument, prepareDocumentOpen])

  const handleViewLibraryDocument = useCallback((url: string) => {
    return handleViewDocument(url, undefined, { restoreBookmark: true })
  }, [handleViewDocument])

  const handleOpenPdfSource = useCallback((id: string, pageIndex: number) => {
    const pdf = uploadedDocuments.find(document => document.sourceKind === 'pdf' && document.id === id)
    if (pdf && pageIndex >= 0 && pageIndex < pdf.sections) {
      void handleViewDocument(pdf.url, { pageIndex })
    }
  }, [handleViewDocument, uploadedDocuments])

  const handleCloseDocument = useCallback(() => {
    setExportUrl(undefined)
    setTranslationSeedDocument(null)
    closeDocumentAudio()
    clearSelectedDocument()
  }, [clearSelectedDocument, closeDocumentAudio])

  const handleTabChange = useCallback((tab: AppTab) => {
    setActiveTab(tab)
  }, [])

  const handleManageAudiobookSave = useCallback(() => {
    clearSelectedDocument({ restoreBrowseScroll: false })
    setActiveTab('audiobooks')
    window.scrollTo({ top: 0 })
  }, [clearSelectedDocument])

  const selectedDocument = useMemo(
    () => (selectedDoc ? libraryDocuments.find((doc) => doc.url === selectedDoc) : undefined),
    [selectedDoc, libraryDocuments],
  )
  const selectedTitle = selectedDocument?.title
  const selectedFormat = selectedDocument?.format
  const canTranslateSelectedDocument =
    !documentOpening && documentLoad.status !== 'error' &&
    translation.readerIsOriginal && selectedDocument?.source === 'upload' &&
    supportsTranslation(selectedFormat)

  const handleRequestDocumentTranslation = useCallback(() => {
    if (!selectedDoc || !canTranslateSelectedDocument || translation.startState.checking) return
    setTranslationSeedDocument({
      title: selectedTitle ?? selectedDoc,
      url: selectedDoc,
      language: readerContainerRef.current?.querySelector<HTMLElement>('article.document-html-surface')?.lang,
    })
  }, [canTranslateSelectedDocument, selectedDoc, selectedTitle, translation.startState.checking])

  const handleViewTranslationProgress = useCallback(() => {
    setTranslationSeedDocument(null)
    closeDocumentAudio()
    clearSelectedDocument({ restoreBrowseScroll: false })
    setActiveTab('translation')
    window.scrollTo({ top: 0 })
  }, [clearSelectedDocument, closeDocumentAudio])

  /** Apply the same post-import behavior to picker, drop, and Open With entry
   * points so one reflowable document opens while batches remain in Library. */
  const finishDocumentFileImport = useCallback(async (result: Awaited<ReturnType<typeof importDocumentBatch>>) => {
    if (!result?.imported.length) {
      return
    }
    setShowDocuments(true)
    if (result.selected === 1 &&
        result.imported.length === 1 &&
        result.imported[0].sourceKind === 'html') {
      await handleViewDocument(result.imported[0].url)
    }
  }, [handleViewDocument, setShowDocuments])

  const handleImportDocumentBatch = useCallback(async () => {
    await finishDocumentFileImport(await importDocumentBatch())
  }, [finishDocumentFileImport, importDocumentBatch])

  const handleImportDocumentPaths = useCallback(async (paths: string[]) => {
    await finishDocumentFileImport(await importDocumentPaths(paths))
  }, [finishDocumentFileImport, importDocumentPaths])

  const eraseBlockedBy = libraryOperationBusy || mynaModel.busy ? 'library' : audiobookActionBusy ? 'audio' : null

  useOpenDocumentRequests({
    busy: libraryOperationBusy || audiobookActionBusy,
    isLibraryBusy: isLibraryOperationBusy,
    onDocuments: async sources => {
      let result: Awaited<ReturnType<typeof importDocumentPaths>>
      try {
        result = await importDocumentPaths(sources, 'open', () => {
          handleCloseDocument()
          setActiveTab('library')
          setShowDocuments(true)
        })
      } catch (error) {
        if (error instanceof Error && error.message === LIBRARY_OPERATION_IN_PROGRESS) {
          return 'deferred'
        }
        throw error
      }
      if (!manageEditorOpen) {
        await finishDocumentFileImport(result)
      }
    },
    onBundle: source => importAudiobookBundle(manageEditorOpen ? undefined : handleViewDocument, source),
  })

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

  const handleScanSetupSubmit = useCallback(async (setup: DocumentScanSetup) => {
    const source = scanSetupSource
    if (!source) {
      return
    }
    setScanSetupSource(null)
    const result = source === 'camera'
      ? await scanDocument(setup)
      : await importDocumentPhotos(setup)
    if (result?.imported.length) {
      setShowDocuments(true)
    }
  }, [importDocumentPhotos, scanDocument, scanSetupSource, setShowDocuments])

  const handleImportAudiobook = useCallback(async () => {
    await importAudiobookBundle(handleViewDocument)
  }, [handleViewDocument, importAudiobookBundle])

  const handleLibraryTransferImported = useCallback(async () => {
    const results = await Promise.allSettled([
      refreshUploadedLibrary().then(handleUserUploadsChanged),
      refreshSavedAudiobooks({ throwOnError: true }),
      refreshTranslations({ throwOnError: true }),
    ])
    const failure = results.find(result => result.status === 'rejected')
    if (failure) {
      throw new Error('Library refresh after transfer failed', { cause: failure.reason })
    }
  }, [handleUserUploadsChanged, refreshSavedAudiobooks, refreshTranslations, refreshUploadedLibrary])

  const handleToggleLibraryDocuments = useCallback(() => {
    setShowDocuments((value) => !value)
  }, [setShowDocuments])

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
    removeResultsForUrl(doc.url)
    clearPhraseFetchCache(doc.url)
    removeFilter(doc.url)
    if (selectedDoc === doc.url) {
      handleCloseDocument()
    }
  }, [confirmDocumentAction, deleteUploadedLibraryDocument, handleCloseDocument, handleManageAudiobookSave, removeFilter, removeResultsForUrl, savedAudiobookDocumentUrls, selectedDoc, t])

  /** Remove every successfully deleted URL from transient search and scope
   * state whether deletion began from document selection or a folder subtree. */
  const applyDeletedDocumentResults = useCallback((result: UploadedDocumentDeleteBatchResult) => {
    const deletedUrls = new Set(result.deleted.map((document) => document.url))
    for (const url of deletedUrls) {
      removeResultsForUrl(url)
      clearPhraseFetchCache(url)
      removeFilter(url)
    }
    if (selectedDoc && deletedUrls.has(selectedDoc)) {
      handleCloseDocument()
    }
  }, [handleCloseDocument, removeFilter, removeResultsForUrl, selectedDoc])

  const handleDeleteUploadedDocuments = useCallback(async (docs: DocumentInfo[]) => {
    const result = await deleteUploadedLibraryDocuments(docs)
    if (!result) {
      return null
    }
    applyDeletedDocumentResults(result)
    return result
  }, [applyDeletedDocumentResults, deleteUploadedLibraryDocuments])

  const handleDeleteUploadedLibraryFolder = useCallback(async (folderId: string) => {
    const result = await deleteLibraryFolder(folderId)
    if (!result) {
      return null
    }
    applyDeletedDocumentResults(result)
    return result
  }, [applyDeletedDocumentResults, deleteLibraryFolder])

  if (selectedDoc) {
    const draft = translation.readerDraft
    const modelName = draft?.modelId && (translation.capabilities?.models.find(model => model.id === draft.modelId)?.name ?? translationModelName(draft.modelId))
    const quantization = modelName?.match(/ (Q4_K_M|Q8_0)$/)?.[1]
    const returnDraft = searchOpenTarget?.returnDraft
    const original = draft && libraryDocuments.find(doc => doc.url === draft.sourceDocumentUrl)
    return (
      <>
        <div ref={readerContainerRef} inert={audiobookActionBusy ? true : undefined}>
          <DocumentViewer
            key={`${selectedDoc}:${selectedDocument?.textStatus ?? ''}:${selectedDocument?.ocrGeneration ?? ''}`}
            url={selectedDoc}
            onExportPdf={selectedFormat === 'pdf' && selectedDocument?.source === 'upload' ? () => setExportUrl(selectedDoc) : undefined}
            format={selectedFormat}
            isTranslationDraft={Boolean(draft)}
            readerNotice={draft && (
              <div className="translation-reader-notice">
                <strong>{savedDraftLabel(draft.retainedOriginals, draft.sourceLanguage, i18n.resolvedLanguage ?? i18n.language, t)}</strong>
                <ul>
                  {modelName && <li>{t('translation.documents.modelFact', {
                    model: quantization ? modelName.slice(0, -quantization.length - 1) : modelName,
                  })}</li>}
                  {quantization && <li>{t('translation.documents.quantizationFact', { value: quantization })}</li>}
                  {draft.retainedOriginals != null && draft.translatedPassages != null && (
                    <li>{t('translation.documents.passageCoverage', {
                      translated: draft.translatedPassages,
                      total: draft.translatedPassages + draft.retainedOriginals,
                    })}</li>
                  )}
                </ul>
                <p>
                  <strong>{t('translation.documents.meaningNoticeLabel')}</strong> — {t('translation.documents.meaningNotice')}
                  {original && !documentOpening && <> {t('translation.documents.comparePassage', { action: t('translation.documents.viewOriginal') })}</>}
                </p>
              </div>
            )}
            onViewOriginal={original && !documentOpening ? path => {
              // The corresponding passage in the source can be in a different spot.
              // Capture the draft's own viewport even when the user is between passages.
              void handleViewDocument(original.url, {
                readerPassagePath: path,
                returnDraft: {
                  url: selectedDoc,
                  scrollY: window.scrollY,
                },
              })
            } : undefined}
            onReturnToDraft={returnDraft && !documentOpening ? () => {
              void handleViewDocument(returnDraft.url, { readerScrollY: returnDraft.scrollY })
            } : undefined}
            content={docContent}
            outline={docOutline}
            className={hasFloatingAudioControls ? 'app-audio-floating' : ''}
            appControls={(
              <>
                {canTranslateSelectedDocument && <TranslateDocumentControl
                  active={translation.startState.checking}
                  onTranslate={handleRequestDocumentTranslation}
                  onViewProgress={handleViewTranslationProgress}
                />}
                <AppSettings
                  open={settingsOpen}
                  onOpenChange={setSettingsOpen}
                  onManageModels={(origin = 'settings') => setModelsOrigin(origin)}
                  themeChoice={theme.choice}
                  onThemeChange={theme.setChoice}
                  developerMode={ttsDiagnosticsEnabled}
                  onDeveloperModeChange={handleTtsDiagnosticsChange}
                  onLibraryImported={handleLibraryTransferImported}
                  semanticSearch={semanticSearch}
                  searchOpen={searchSettingsOpen}
                  onSearchOpenChange={setSearchSettingsOpen}
                  eraseBlockedBy={eraseBlockedBy}
                />
              </>
            )}
            headerControls={(
              <>
                {selectedFormat === 'pdf' && selectedDocument && (
                  <PdfRecognitionPrompt
                    key={selectedDocument.url}
                    documentUrl={selectedDocument.url}
                    pageCount={selectedDocument.sections}
                    legacyImport={selectedDocument.source === 'upload' && !selectedDocument.ocrGeneration}
                    textStatus={selectedDocument.textStatus}
                    status={documentImport}
                    onCancel={cancelDocumentBatch}
                    onRecognize={recognizeDocumentText}
                    mynaInstalled={mynaModel.status?.installed}
                    onManageOcr={mynaModel.status && !mynaModel.status.installed
                      ? () => setModelsOrigin('ocr') : undefined}
                    review={uploadedDocuments.find(doc => doc.url === selectedDoc)?.ocrReview}
                    exportOpen={exportUrl === selectedDoc}
                    onCloseExport={() => setExportUrl(undefined)}
                    onDone={dismissDocumentImportStatus}
                    onExportNotice={pdfNotice.showNotice}
                  />
                )}
                <AudioControls
                  {...audioControlsProps}
                  playAnywhere={{
                    browsing: readerPlayback.browsing,
                    pending: readerPlayback.pending,
                    capturing: readerPlayback.capturing,
                    feedback: readerPlayback.feedback,
                    onPlayFromHere: readerPlayback.playFromHere,
                    onPlayFromBeginning: readerPlayback.playFromBeginning,
                    onReturnToAudio: readerPlayback.returnToAudio,
                    onSnapshotSelection: readerPlayback.snapshotSelection,
                    onPlayFromSelection: readerPlayback.playFromSelection,
                    onSelectionMenuClose: readerPlayback.clearSelection,
                  }}
                  onManageSave={handleManageAudiobookSave}
                  onOpenAudioSetup={() => setReaderAudioSetupOpen(true)}
                />
              </>
            )}
            floatingControls={audioControlsProps.canPlayAudiobook && !hasFloatingAudioControls ? (
              <ReaderPassageAction
                pending={readerPlayback.pending}
                onSnapshotSelection={readerPlayback.snapshotSelection}
                onPlayFromHere={readerPlayback.playFromHere}
                onPlayFromSelection={readerPlayback.playFromSelection}
              />
            ) : undefined}
            beforeDocument={<TtsDiagnosticsPanel enabled={ttsDiagnosticsEnabled} />}
            ttsHighlight={ttsHighlight}
            audioFollowPolicy={readerPlayback.followPolicy}
            onReaderBrowse={readerPlayback.browse}
            onSelectionIntent={audioControlsProps.canPlayAudiobook ? readerPlayback.selectionActions : undefined}
            onTextTargetApiChange={readerPlayback.register}
            searchTarget={searchOpenTarget}
            onOpenPdfSource={handleOpenPdfSource}
            restoreBookmark={restoreBookmark}
            loading={documentLoad.status === 'loading' && documentLoad.url === selectedDoc}
            restoringDocument={documentLoad.status === 'restoring' && documentLoad.url === selectedDoc}
            onRestoringDocumentComplete={completeRestoringDocument}
            loadError={documentLoad.status === 'error' && documentLoad.url === selectedDoc ? documentLoad.message : undefined}
            onClose={handleCloseDocument}
          />
        </div>
        {audiobookActionBusy && <AppBusyOverlay message={audiobookActionMessage} />}
        {actionNotice}
        {readerAudioSetupOpen && (
          <AudioSetupDialog
            audioSetup={{
              ...audioSetupProps,
              onOpenManageModels: isTauri() ? () => {
                setReaderAudioSetupOpen(false)
                setModelsOrigin('audio')
              } : undefined,
              debugEnabled: ttsDiagnosticsEnabled,
              onDiagnosticsChange: handleTtsDiagnosticsChange,
            }}
            title={t('tts.audiobooks.audioSetup')}
            onClose={() => setReaderAudioSetupOpen(false)}
          />
        )}
        {translationSeedDocument?.url === selectedDoc && <TranslateDocumentDialog
          key={selectedDoc}
          document={translationSeedDocument}
          translation={translation}
          suspended={modelsOrigin === 'reader-translation'}
          onManageModels={() => setModelsOrigin('reader-translation')}
          onClose={() => setTranslationSeedDocument(null)}
          onViewProgress={handleViewTranslationProgress}
          onViewSavedDraft={handleViewLibraryDocument}
        />}
        {manageModelsDialog}
        {documentConfirmationDialog}
        {audiobook.confirmationDialog}
      </>
    )
  }

  return (
    <div className="app app-browse">
      <div
        className={audiobookActionBusy ? 'app-header-shell app-header-shell-busy' : 'app-header-shell'}
        inert={audiobookActionBusy ? true : undefined}
      >
        <AppHeader actions={(
          <AppSettings
            open={settingsOpen}
            onOpenChange={setSettingsOpen}
            onManageModels={(origin = 'settings') => setModelsOrigin(origin)}
            themeChoice={theme.choice}
            onThemeChange={theme.setChoice}
            developerMode={ttsDiagnosticsEnabled}
            onDeveloperModeChange={handleTtsDiagnosticsChange}
            onLibraryImported={handleLibraryTransferImported}
            semanticSearch={semanticSearch}
            searchOpen={searchSettingsOpen}
            onSearchOpenChange={setSearchSettingsOpen}
            eraseBlockedBy={eraseBlockedBy}
          />
        )} />
      </div>

      <div inert={audiobookActionBusy ? true : undefined}>
        <TabNav
          active={activeTab}
          busyTabs={{
            library: documentImport.status === 'recognizing' && documentImport.format === 'pdf-ocr',
            translation: translation.startState.checking,
            audiobooks: audiobooksPanelProps.isSaving,
          }}
          onChange={handleTabChange}
        />

        {activeTab === 'search' && (
          <SearchTab
            semanticEnabled={semanticSearch.enabled}
            semanticStatus={semanticSearch.provider?.downloadingFormat ? 'downloading'
              : isTauri() && !semanticSearch.provider && !semanticSearch.statusError && !semanticSearch.operation ? 'checking'
                : semanticSearchStatus(semanticSearch)}
            hasStoredIndex={!!semanticSearch.index?.hasStoredIndex}
            onOpenSearchSettings={() => setSearchSettingsOpen(true)}
            conceptualState={conceptualResults}
            resultView={searchResultView}
            onResultViewChange={setSearchResultView}
            searchRequest={searchRequest}
            onViewConceptualResult={handleViewDocument}
            mode={searchMode}
            onModeChange={setSearchMode}
            query={query}
            queryError={queryError}
            disabled={!pagefindReady && uploadedDocuments.length === 0}
            onChangeQuery={handleSearch}
            onSubmitSearch={submitSearch}
            groupedDocs={searchGroupedDocs}
            collapsedAuthors={searchCollapsedAuthors}
            docFilterLower={searchDocFilterLower}
            documentFilter={searchDocumentFilter}
            libraryOrganization={uploadedLibraryOrganization}
            selectedFilters={selectedFilters}
            scopeMode={searchScopeMode}
            scopeUrls={searchScopeUrls}
            scopeActive={searchScopeActive}
            filterTitleByUrl={searchFilterTitleByUrl}
            onFilterChange={setSearchDocumentFilter}
            onToggleFilter={toggleFilter}
            onToggleAllInGroup={toggleAllInGroup}
            onToggleAuthor={toggleSearchAuthor}
            onClearFilters={clearFilters}
            onScopeModeChange={setSearchScopeMode}
            results={results}
            loading={loading}
            searchFailed={searchFailed}
            searchPhase={searchPhase}
            searchableDocumentCount={searchableDocumentCount}
            submittedQuery={submittedQuery}
            lastSearchInfo={lastSearchInfo}
            openingDisabled={documentOpening}
            openingDocumentUrl={documentLoad.status === 'loading' ? documentLoad.url : undefined}
            onViewResult={(result, target) => handleViewDocument(result.url, target)}
          />
        )}

        {activeTab === 'library' && (
          <LibraryTab
            documentsLoading={documentsLoading}
            showDocuments={showDocuments}
            allDocuments={libraryDocuments}
            audioSavedOnly={audioSavedOnly}
            bookmarkedDocumentUrls={bookmarkedDocumentUrls}
            savedAudiobookDocumentUrls={savedAudiobookDocumentUrls}
            documentFilter={libraryDocumentFilter}
            groupedDocs={libraryGroupedDocs}
            docFilterLower={libraryDocFilterLower}
            documentImport={documentImport}
            operationBusy={libraryOperationBusy}
            documentScannerSupported={documentScanner.supported}
            documentPhotoImportSupported={documentScanner.photoImportSupported}
            libraryOrganization={uploadedLibraryOrganization}
            manageEditorOpen={manageEditorOpen}
            onManageEditorOpenChange={setManageEditorOpen}
            documentOpening={documentOpening}
            openingDocumentUrl={documentLoad.status === 'loading' ? documentLoad.url : undefined}
            collapsedAuthors={libraryCollapsedAuthors}
            onToggleShow={handleToggleLibraryDocuments}
            onFilterChange={setLibraryDocumentFilter}
            onAudioSavedOnlyChange={setAudioSavedOnly}
            onCreateLibraryFolder={createLibraryFolder}
            onDeleteDocument={handleDeleteUploadedDocument}
            onDeleteDocuments={handleDeleteUploadedDocuments}
            onDeleteLibraryFolder={handleDeleteUploadedLibraryFolder}
            onDismissDocumentImportStatus={dismissDocumentImportStatus}
            onMoveLibraryItems={moveLibraryItems}
            onRecognizeDocument={recognizeDocumentText}
            onRenameLibraryFolder={renameLibraryFolder}
            onToggleAuthor={toggleLibraryAuthor}
            onViewAudiobooks={handleManageAudiobookSave}
            onUpdateDocumentTitle={async (documentUrl, title) => {
              await updateDocumentTitle(documentUrl, title)
            }}
            onImportDocumentBatch={handleImportDocumentBatch}
            onImportDocumentFolder={handleImportDocumentFolder}
            onImportDocumentPaths={handleImportDocumentPaths}
            onImportPastedText={handleImportPastedText}
            onImportDocumentPhotos={() => setScanSetupSource('photos')}
            onScanDocument={() => setScanSetupSource('camera')}
            onCancelDocumentBatch={cancelDocumentBatch}
            onViewDocument={handleViewLibraryDocument}
          />
        )}

        {activeTab === 'translation' && (
          <section className="tab-panel" role="tabpanel" aria-label={t('navigation.translation')}>
            <TranslationPanel
              {...translation}
              modelOperationBusy={Boolean(translation.modelInstallState.installingModelId || translation.modelRemoveState.removingModelId)}
              onManageModels={() => setModelsOrigin('translation')}
              onTranslateText={() => setTranslateTextOpen(true)}
              reopenSetupRequest={reopenSetupRequest}
              onOpenTranslatedDocument={handleViewDocument}
            />
            {translateTextOpen && <TranslateDocumentDialog
              onImportText={importPastedText}
              translation={translation}
              suspended={modelsOrigin === 'text-translation'}
              onManageModels={() => setModelsOrigin('text-translation')}
              onViewProgress={() => setTranslateTextOpen(false)}
              onViewSavedDraft={handleViewDocument}
              onClose={() => setTranslateTextOpen(false)}
            />}
          </section>
        )}

        {activeTab === 'audiobooks' && (
          <AudiobooksTab
            audiobooksPanelProps={audiobooksPanelProps}
            reopenSetupRequest={reopenAudioSetupRequest}
            audioSetupProps={{
              ...audioSetupProps,
              onOpenManageModels: isTauri() ? () => setModelsOrigin('audio') : undefined,
            }}
            audiobookImport={audiobookImport}
            documentOpening={documentOpening}
            ttsDiagnosticsEnabled={ttsDiagnosticsEnabled}
            onDiagnosticsChange={handleTtsDiagnosticsChange}
            onImportAudiobook={handleImportAudiobook}
            onOpenSaved={(record) => {
              void openSavedAudiobook(record, handleViewDocument)
            }}
          />
        )}
      </div>
      {audiobookActionBusy && <AppBusyOverlay message={audiobookActionMessage} />}
      {actionNotice}
      {scanSetupSource && (
        <ScanSetupDialog
          source={scanSetupSource}
          onCancel={() => setScanSetupSource(null)}
          onSubmit={(setup) => {
            void handleScanSetupSubmit(setup)
          }}
        />
      )}
      {manageModelsDialog}
      {documentConfirmationDialog}
      {audiobook.confirmationDialog}
    </div>
  )
}

function ActionNotice({ notice, dismissLabel, onDismiss }: {
  notice: ActionNoticeState
  dismissLabel: string
  onDismiss: () => void
}) {
  return (
    <div className={'app-action-toast app-action-toast-' + notice.status}
      role={notice.status === 'error' ? 'alert' : 'status'} aria-live="polite">
      <span dir="auto">{notice.message}</span>
      <button type="button" className="app-action-toast-dismiss"
        aria-label={dismissLabel} onClick={onDismiss}>×</button>
    </div>
  )
}

function AppBusyOverlay({ message }: { message: string }) {
  return (
    <div
      className="app-busy-overlay"
      role="status"
      aria-live="polite"
      aria-label={message}
    >
      <div className="app-busy-card">
        <span className="spinner" aria-hidden="true" />
        <span dir="auto">{message}</span>
      </div>
    </div>
  )
}

export default App
