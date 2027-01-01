// @vitest-environment jsdom
import {
  act,
  useLayoutEffect,
} from 'react'
import { createRoot } from 'react-dom/client'
import {
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import '../i18n'
import { DocumentsPanel } from '../components/DocumentsPanel/DocumentsPanel'
import * as scanner from '../document-scanner/documentScanner'
import * as uploads from '../uploads/DocumentUploads'
import {
  recognizePdfDocument,
  PdfRecognitionNoTextError,
  PDF_OCR_NO_TEXT,
} from '../pdf/ocr/recognizePdf'
import { indexImportedPdfs } from '../pdf/pdfImport'
import { PDF_OCR_INTERRUPTED } from '../pdf/ocr/pdfRecognitionJob'
import { useUploadedLibrary } from './useUploadedLibrary'

vi.mock('../document-scanner/documentScanner', () => ({
  scanDocument: vi.fn(),
  importDocumentPhotos: vi.fn(),
}))
vi.mock('../uploads/DocumentUploads', async importOriginal => ({
  ...await importOriginal<typeof import('../uploads/DocumentUploads')>(),
  cancelDocumentBatch: vi.fn(),
  createUploadedLibraryFolder: vi.fn(),
  deleteUploadedDocuments: vi.fn(),
  discardUploadedPdfRecognition: vi.fn(),
  deleteUploadedLibraryFolder: vi.fn(),
  getUploadedLibraryOrganization: vi.fn(),
  importDocumentFolder: vi.fn(),
  importDocumentPaths: vi.fn(),
  importPastedText: vi.fn(),
  listUploadedDocuments: vi.fn(),
  listenDocumentBatchProgress: vi.fn(),
  listenDocumentDeleteProgress: vi.fn(),
  renameUploadedLibraryFolder: vi.fn(),
  updateUploadedDocumentTitle: vi.fn(),
}))
vi.mock('../pdf/ocr/recognizePdf', async original => ({
  ...await original<typeof import('../pdf/ocr/recognizePdf')>(),
  recognizePdfDocument: vi.fn(),
}))
vi.mock('../pdf/pdfImport', () => ({ indexImportedPdfs: vi.fn() }))

const document: uploads.UploadedDocument = {
  id: 'book',
  url: '/uploads/book.html',
  title: 'Test book',
  format: 'html',
  sourceKind: 'html',
  sections: 1,
  importedAtMs: 1,
  bytes: 100,
  textStatus: 'ready',
}

const imported: uploads.UploadedDocumentBatchResult = {
  selected: 2,
  processed: 1,
  imported: [document],
  alreadyInLibrary: [],
  failures: [],
  cancelled: false,
}

const folder: uploads.UploadedLibraryFolder = {
  id: 'folder',
  name: 'Research',
  depth: 0,
  sortOrder: 0,
  createdAtMs: 1,
  updatedAtMs: 1,
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (error: Error) => void
  const promise = new Promise<T>((done, fail) => {
    resolve = done
    reject = fail
  })
  return {
    promise,
    resolve,
    reject,
  }
}

async function mount(onViewDocument?: (url: string) => void) {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const host = window.document.createElement('div')
  const viewKey = 'papercut.library-view.v1'
  const previousView = localStorage.getItem(viewKey)
  if (onViewDocument) {
    localStorage.setItem(viewKey, 'list')
    vi.stubGlobal('CSS', { escape: (value: string) => value.replace(/[^a-zA-Z0-9_-]/g, character => `\\${character}`) })
    window.document.body.appendChild(host)
  }
  const root = createRoot(host)
  let library!: ReturnType<typeof useUploadedLibrary>
  function Test() {
    const current = useUploadedLibrary()
    useLayoutEffect(() => {
      library = current
    }, [current])
    if (!onViewDocument) {
      return null
    }
    const docs = current.uploadedDocuments.map(upload => ({
      ...upload,
      source: 'upload' as const,
    }))
    return (
      <DocumentsPanel
        allDocuments={docs}
        groupedDocs={[{
          author: 'Uploads',
          docs,
        }]}
        libraryOrganization={current.uploadedLibraryOrganization}
        showDocuments
        collapsedAuthors={new Set()}
        documentFilter=""
        docFilterLower=""
        documentsLoading={false}
        onViewDocument={onViewDocument}
        onFilterChange={vi.fn()}
        onToggleAuthor={vi.fn()}
        onToggleShow={vi.fn()}
        onCreateLibraryFolder={current.createLibraryFolder}
        onDeleteDocuments={current.deleteDocuments}
        onDeleteLibraryFolder={current.deleteLibraryFolder}
        onMoveLibraryItems={current.moveLibraryItems}
        onRenameLibraryFolder={current.renameLibraryFolder}
      />
    )
  }
  async function dispose() {
    try {
      await act(() => root.unmount())
    } finally {
      vi.unstubAllGlobals()
      host.remove()
      if (onViewDocument) {
        if (previousView === null) {
          localStorage.removeItem(viewKey)
        } else {
          localStorage.setItem(viewKey, previousView)
        }
      }
    }
  }
  try {
    await act(() => root.render(<Test />))
  } catch (error) {
    await dispose()
    throw error
  }
  return {
    host,
    get library() {
      return library
    },
    async start() {
      let operation!: ReturnType<typeof library.importDocumentPaths>
      await act(async () => {
        operation = library.importDocumentPaths(['/fixtures/book.txt'])
      })
      return { operation }
    },
    dispose,
  }
}

beforeEach(() => {
  vi.resetAllMocks()
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([])
  vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue({
    folders: [],
    documentLocations: [],
  })
  vi.mocked(uploads.listenDocumentBatchProgress).mockResolvedValue(() => {})
  vi.mocked(indexImportedPdfs).mockImplementation(async result => result)
})

const book = {
  ...document,
  id: 'aa',
  url: '/uploads/aa.html',
}
const copies = {
  ...imported,
  processed: 2,
  imported: [book, book],
  alreadyInLibrary: ['copy.html'],
}
const organized = {
  folders: [folder, {
    ...folder,
    id: 'child',
    parentId: folder.id,
    depth: 1,
    name: 'Notes',
  }],
  documentLocations: [{
    documentId: book.id,
    folderId: 'child',
    sortOrder: 0,
  }],
}

it('publishes folder imports together and opens repeated content once in the mounted List', async () => {
  const errors = vi.spyOn(console, 'error')
  const open = vi.fn()
  const startup = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(startup.promise)
  const view = await mount(open)
  const inventory = deferred<uploads.UploadedDocument[]>()
  const organization = deferred<uploads.UploadedLibraryOrganization>()
  vi.mocked(uploads.importDocumentFolder).mockResolvedValue(copies)
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(inventory.promise)
  vi.mocked(uploads.getUploadedLibraryOrganization).mockReturnValueOnce(organization.promise)
  try {
    let operation!: ReturnType<typeof view.library.importDocumentFolder>
    await act(async () => {
      operation = view.library.importDocumentFolder()
    })
    expect(view.library.documentImport.refreshing).toBe(true)
    expect.soft(view.host.textContent).not.toContain(book.title)
    await act(() => inventory.resolve([book]))
    expect.soft(view.library.uploadedDocuments).toEqual([])
    await act(async () => {
      organization.resolve(organized)
      expect(await operation).toEqual(copies)
    })
    await act(() => startup.resolve([]))
    expect(view.library.uploadedDocuments).toEqual([book])
    expect(view.library.uploadedLibraryOrganization).toEqual(organized)
    expect.soft(errors.mock.calls.flat().join(' ')).not.toMatch(/same key/i)
    expect.soft(view.host.textContent).not.toContain(book.title)
    for (const [index, name] of ['Research', 'Notes'].entries()) {
      const button = view.host.querySelectorAll<HTMLButtonElement>('.uploaded-library-name-button')[index]
      expect(button?.textContent).toBe(name + ' (1)')
      await act(() => button.click())
    }
    const buttons = view.host.querySelectorAll<HTMLButtonElement>('.document-row-action-view')
    expect(buttons).toHaveLength(1)
    expect(buttons[0].closest('[role="row"]')?.getAttribute('aria-level')).toBe('3')
    await act(() => buttons[0].click())
    expect(open).toHaveBeenCalledWith(book.url)
  } finally {
    errors.mockRestore()
    await view.dispose()
  }
})

it.each([
  ['inventory', 'cancelled'],
  ['organization', 'imported'],
  ['organization', 'error'],
])('recovers from a failed %s read while retaining the %s outcome', async (failed, status) => {
  const view = await mount(vi.fn())
  const latest = {
    ...book,
    title: 'Updated title',
  }
  const batch = {
    ...copies,
    selected: status === 'imported' ? 2 : 4,
    processed: status === 'error' ? 3 : 2,
    imported: [book, latest],
    cancelled: status !== 'imported',
    failures: status === 'error' ? [{
      fileName: 'bad.txt',
      error: 'Unreadable',
    }] : [],
  }
  const unlisten = vi.fn()
  vi.mocked(uploads.listenDocumentBatchProgress).mockResolvedValue(unlisten)
  vi.mocked(uploads.importDocumentFolder).mockResolvedValue(batch)
  if (failed === 'inventory') {
    vi.mocked(uploads.listUploadedDocuments).mockRejectedValueOnce(new Error(failed))
  } else {
    vi.mocked(uploads.getUploadedLibraryOrganization).mockRejectedValueOnce(new Error(failed))
  }
  try {
    await act(async () => {
      expect(await view.library.importDocumentFolder()).toEqual(batch)
    })
    expect(view.library.uploadedDocuments).toEqual([latest])
    expect(view.host.textContent).toContain(latest.title)
    expect(view.library.documentImport).toMatchObject({
      status,
      libraryRefreshFailed: true,
      batchResult: {
        ...batch,
        imported: [book, latest],
      },
    })
    expect(unlisten).toHaveBeenCalledOnce()
    vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue(organized)
    vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([latest])
    await act(() => view.library.refreshUploadedLibrary())
    expect(view.library.documentImport.libraryRefreshFailed).toBe(false)
    expect(view.library.uploadedLibraryOrganization).toEqual(organized)
    expect(view.host.textContent).not.toContain(latest.title)
    expect(view.host.textContent).toContain('Research (1)')
  } finally {
    await view.dispose()
  }
})

it('publishes file drops immediately with one updated row per ID while preserving source counts', async () => {
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([document, book])
  const view = await mount()
  const latest = {
    ...book,
    title: 'Updated title',
  }
  const inventory = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(inventory.promise)
  vi.mocked(uploads.importDocumentPaths).mockResolvedValue({
    ...copies,
    imported: [book, latest],
    alreadyInLibrary: ['book.html', 'copy.html'],
  })
  try {
    let operation!: ReturnType<typeof view.library.importDocumentPaths>
    await act(async () => {
      operation = view.library.importDocumentPaths(['/book.html', '/copy.html'])
    })
    expect(view.library.uploadedDocuments).toEqual([latest, document])
    await act(async () => {
      inventory.resolve([latest, document])
      expect(await operation).toMatchObject({
        imported: [book, latest],
        alreadyInLibrary: ['book.html', 'copy.html'],
      })
    })
  } finally {
    await view.dispose()
  }
})

it('releases the listener when cancelled before the folder picker starts', async () => {
  const listener = deferred<() => void>()
  const unlisten = vi.fn()
  vi.mocked(uploads.listenDocumentBatchProgress).mockReturnValue(listener.promise)
  const view = await mount()
  try {
    await act(async () => {
      const operation = view.library.importDocumentFolder()
      await view.library.cancelDocumentBatch()
      listener.resolve(unlisten)
      expect(await operation).toBeNull()
    })
    expect(uploads.importDocumentFolder).not.toHaveBeenCalled()
    expect(uploads.cancelDocumentBatch).not.toHaveBeenCalled()
    expect(unlisten).toHaveBeenCalledOnce()
    expect(view.library.documentImport.status).toBe('cancelled')
  } finally {
    await view.dispose()
  }
})

it('lets a newer pending refresh restore folder placement after fallback', async () => {
  const view = await mount()
  const first = deferred<uploads.UploadedDocument[]>()
  const next = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(first.promise).mockReturnValueOnce(next.promise)
  vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue(organized)
  vi.mocked(uploads.importDocumentFolder).mockResolvedValue(copies)
  try {
    let operation!: ReturnType<typeof view.library.importDocumentFolder>
    await act(async () => {
      operation = view.library.importDocumentFolder()
    })
    const refresh = view.library.refreshUploadedLibrary({ requireReconciled: true })
    await act(async () => {
      first.resolve([book])
      expect(await operation).toEqual(copies)
    })
    expect(view.library.documentImport.libraryRefreshFailed).toBe(true)
    expect(view.library.uploadedDocuments).toEqual([book])
    await act(async () => {
      next.resolve([book])
      await refresh
    })
    expect(view.library.uploadedLibraryOrganization).toEqual(organized)
    expect(view.library.documentImport.libraryRefreshFailed).toBe(false)
  } finally {
    await view.dispose()
  }
})

it('keeps a newer snapshot when the older folder refresh fails last', async () => {
  const view = await mount()
  const first = deferred<uploads.UploadedDocument[]>()
  const updated = {
    ...book,
    title: 'Newer title',
  }
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(first.promise).mockResolvedValueOnce([updated])
  vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue(organized)
  vi.mocked(uploads.importDocumentFolder).mockResolvedValue(copies)
  try {
    let operation!: ReturnType<typeof view.library.importDocumentFolder>
    await act(async () => {
      operation = view.library.importDocumentFolder()
    })
    await act(() => view.library.refreshUploadedLibrary({ requireReconciled: true }))
    expect(view.library.uploadedDocuments).toEqual([updated])
    await act(async () => {
      first.reject(new Error('Older inventory failed'))
      expect(await operation).toEqual(copies)
    })
    expect(view.library.uploadedDocuments).toEqual([updated])
    expect(view.library.uploadedLibraryOrganization).toEqual(organized)
    expect(view.library.documentImport).toMatchObject({
      status: 'imported',
      libraryRefreshFailed: false,
      batchResult: copies,
    })
  } finally {
    await view.dispose()
  }
})

it('cancels the native import and indexes its already copied files', async () => {
  const native = deferred<uploads.UploadedDocumentBatchResult>()
  vi.mocked(uploads.importDocumentPaths).mockReturnValue(native.promise)
  vi.mocked(uploads.cancelDocumentBatch).mockResolvedValue(true)
  const view = await mount()
  try {
    const { operation } = await view.start()
    await act(async () => view.library.cancelDocumentBatch())
    expect(uploads.cancelDocumentBatch).toHaveBeenCalledOnce()
    expect(view.library.documentImport.cancelRequested).toBe(true)
    await act(async () => {
      native.resolve({
        ...imported,
        cancelled: true,
      })
      expect(await operation).toMatchObject({
        cancelled: true,
        imported: [document],
      })
    })
    expect(vi.mocked(indexImportedPdfs).mock.calls[0][1]?.signal?.aborted).toBe(false)
    expect(view.library.documentImport.status).toBe('cancelled')
  } finally {
    await view.dispose()
  }
})

it('aborts frontend indexing after native import has returned', async () => {
  const frontend = deferred<uploads.UploadedDocumentBatchResult>()
  vi.mocked(uploads.importDocumentPaths).mockResolvedValue(imported)
  vi.mocked(indexImportedPdfs).mockReturnValue(frontend.promise)
  const view = await mount()
  try {
    const { operation } = await view.start()
    await act(async () => view.library.cancelDocumentBatch())
    expect(uploads.cancelDocumentBatch).not.toHaveBeenCalled()
    expect(vi.mocked(indexImportedPdfs).mock.calls[0][1]?.signal?.aborted).toBe(true)
    await act(async () => {
      frontend.resolve({
        ...imported,
        cancelled: true,
      })
      await operation
    })
    expect(view.library.documentImport.status).toBe('cancelled')
  } finally {
    await view.dispose()
  }
})

it('keeps completed imports when Cancel is late and leaves the next import alone', async () => {
  const first = deferred<uploads.UploadedDocumentBatchResult>()
  const next = deferred<uploads.UploadedDocumentBatchResult>()
  const oldCancel = deferred<boolean>()
  vi.mocked(uploads.importDocumentPaths).mockReturnValueOnce(first.promise).mockReturnValueOnce(next.promise)
  vi.mocked(uploads.cancelDocumentBatch).mockRejectedValueOnce(new Error('Cancel unavailable')).mockReturnValueOnce(oldCancel.promise)
  const view = await mount()
  try {
    const { operation } = await view.start()
    await act(async () => view.library.cancelDocumentBatch())
    expect(view.library.documentImport).toMatchObject({
      cancelRequested: false,
      cancelError: 'Cancel unavailable',
    })
    let cancelling!: Promise<void>
    await act(async () => {
      cancelling = view.library.cancelDocumentBatch()
    })
    await act(async () => {
      first.resolve(imported)
      await operation
    })
    expect(vi.mocked(indexImportedPdfs).mock.calls[0][1]?.signal?.aborted).toBe(false)
    expect(view.library.documentImport.status).toBe('imported')
    const second = await view.start()
    await act(async () => {
      oldCancel.resolve(true)
      await cancelling
    })
    expect(view.library.documentImport).toEqual({
      status: 'importing',
      format: 'drop',
    })
    await act(async () => {
      next.resolve(imported)
      await second.operation
    })
  } finally {
    await view.dispose()
  }
})

it('returns a committed pasted document when the Library refresh fails', async () => {
  const view = await mount()
  vi.mocked(uploads.importPastedText).mockResolvedValue(document)
  vi.mocked(uploads.getUploadedLibraryOrganization).mockRejectedValue(new Error('Cannot read folders'))
  try {
    await act(async () => {
      expect(await view.library.importPastedText('Test book', 'Example text')).toEqual(document)
    })
    expect(view.library.uploadedDocuments).toEqual([document])
    expect(view.library.documentImport).toMatchObject({
      status: 'imported',
      libraryRefreshFailed: true,
    })
  } finally {
    await view.dispose()
  }
})

it('applies confirmed folder creation and rename even if document inventory cannot refresh', async () => {
  const view = await mount()
  const renamed = {
    ...folder,
    name: 'Renamed folder',
  }
  vi.mocked(uploads.listUploadedDocuments).mockRejectedValue(new Error('Cannot read documents'))
  vi.mocked(uploads.createUploadedLibraryFolder).mockResolvedValue(folder)
  vi.mocked(uploads.renameUploadedLibraryFolder).mockResolvedValue(renamed)
  try {
    await act(() => view.library.createLibraryFolder(null, folder.name))
    expect(view.library.uploadedLibraryOrganization.folders).toEqual([folder])
    expect(view.library.documentImport.libraryRefreshFailed).toBe(true)
    await act(() => view.library.renameLibraryFolder(folder.id, renamed.name))
    expect(view.library.uploadedLibraryOrganization.folders).toEqual([renamed])
    expect(view.library.documentImport.libraryRefreshFailed).toBe(true)
  } finally {
    await view.dispose()
  }
})

it.each([true, false])('reconciles a folder subtree after deletion with refresh failure: %s', async (deleted) => {
  const child = {
    ...folder,
    id: 'child',
    parentId: folder.id,
    depth: 1,
  }
  const sibling = {
    ...folder,
    id: 'sibling',
  }
  vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue({
    folders: [folder, child, sibling],
    documentLocations: [],
  })
  const view = await mount()
  vi.mocked(uploads.getUploadedLibraryOrganization).mockRejectedValue(new Error('Cannot read folders'))
  vi.mocked(uploads.listenDocumentDeleteProgress).mockResolvedValue(() => {})
  vi.mocked(uploads.deleteUploadedLibraryFolder).mockResolvedValue({
    selected: deleted ? 0 : 1,
    processed: deleted ? 0 : 1,
    deleted: [],
    failures: deleted ? [] : [{
      documentUrl: '/uploads/locked.html',
      error: 'Locked',
    }],
    bytesFreed: 0,
  })
  try {
    await act(() => view.library.deleteLibraryFolder(folder.id))
    expect(view.library.documentImport).toMatchObject({
      deletingFolder: true,
      status: deleted ? 'deleted' : 'error',
    })
    expect(view.library.uploadedLibraryOrganization.folders).toEqual(deleted ? [sibling] : [folder, child, sibling])
    expect(view.library.documentImport.libraryRefreshFailed).toBe(true)
  } finally {
    await view.dispose()
  }
})

it('keeps the result of a partial delete and removes confirmed rows when refresh fails', async () => {
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([document])
  const view = await mount()
  const deleteResult: uploads.UploadedDocumentDeleteBatchResult = {
    selected: 2,
    processed: 2,
    deleted: [{
      id: document.id,
      url: document.url,
      bytesFreed: 100,
    }],
    failures: [{
      documentUrl: '/uploads/locked.html',
      error: 'Locked',
    }],
    bytesFreed: 100,
  }
  vi.mocked(uploads.listenDocumentDeleteProgress).mockResolvedValue(() => {})
  vi.mocked(uploads.deleteUploadedDocuments).mockResolvedValue(deleteResult)
  vi.mocked(uploads.getUploadedLibraryOrganization).mockRejectedValue(new Error('Cannot read folders'))
  try {
    await act(async () => {
      expect(await view.library.deleteDocuments([{
        title: document.title,
        url: document.url,
        source: 'upload',
      }])).toEqual(deleteResult)
    })
    expect(view.library.uploadedDocuments).toEqual([])
    expect(view.library.documentImport).toMatchObject({
      status: 'error',
      deleteResult,
      libraryRefreshFailed: true,
    })
    vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([])
    vi.mocked(uploads.getUploadedLibraryOrganization).mockResolvedValue({
      folders: [],
      documentLocations: [],
    })
    await act(() => view.library.refreshUploadedLibrary())
    expect(view.library.documentImport).toMatchObject({
      status: 'error',
      deleteResult,
      libraryRefreshFailed: false,
    })
  } finally {
    await view.dispose()
  }
})

it('keeps the accepted Library inventory when the startup read finishes last', async () => {
  const startup = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(startup.promise).mockResolvedValue([document])
  const view = await mount()
  try {
    await act(() => view.library.refreshUploadedLibrary())
    await act(() => startup.resolve([]))
    expect(view.library.uploadedDocuments).toEqual([document])
  } finally {
    await view.dispose()
  }
})

it('reports a strict refresh that was superseded before any newer inventory applied', async () => {
  const view = await mount()
  const older = deferred<uploads.UploadedDocument[]>()
  const newer = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(older.promise).mockReturnValueOnce(newer.promise)
  try {
    await act(async () => {
      const refresh = view.library.refreshUploadedLibrary({ requireReconciled: true })
      const rejected = expect(refresh).rejects.toThrow('superseded')
      const next = view.library.refreshUploadedLibrary()
      older.resolve([])
      await rejected
      newer.resolve([document])
      await next
    })
    expect(view.library.uploadedDocuments).toEqual([document])
  } finally {
    await view.dispose()
  }
})

it('discards an inventory read started before a confirmed rename', async () => {
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([document])
  const view = await mount()
  const stale = deferred<uploads.UploadedDocument[]>()
  const renamed = {
    ...document,
    title: 'Renamed book',
  }
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(stale.promise)
  vi.mocked(uploads.updateUploadedDocumentTitle).mockResolvedValue(renamed)
  try {
    let refresh!: Promise<void>
    await act(() => {
      refresh = view.library.refreshUploadedLibrary()
    })
    await act(async () => {
      await view.library.updateDocumentTitle(document.url, renamed.title)
    })
    await act(async () => {
      stale.resolve([document])
      await refresh
    })
    expect(view.library.uploadedDocuments).toEqual([renamed])
  } finally {
    await view.dispose()
  }
})

it('offers interrupted OCR recovery after a Library operation overtakes the startup read', async () => {
  const pdf = {
    ...document,
    id: 'abcdef',
    url: '/uploads/abcdef.pdf',
    sourceKind: 'pdf',
    ocrGeneration: 2,
  } as const
  const startup = deferred<uploads.UploadedDocument[]>()
  vi.mocked(uploads.listUploadedDocuments).mockReturnValueOnce(startup.promise).mockResolvedValue([pdf, document])
  vi.mocked(uploads.importPastedText).mockResolvedValue(document)
  const marker = 'papercut.pdfRecognitionJob.v1'
  localStorage.setItem(marker, JSON.stringify({
    documentUrl: pdf.url,
    language: 'eng',
    engine: 'myna',
    attempt: 'interrupted-attempt',
    generation: 2,
    sessionId: 'previous-session',
  }))
  const view = await mount()
  try {
    await act(() => view.library.importPastedText('Test book', 'Example text'))
    await act(() => startup.resolve([]))
    expect(view.library.documentImport.status).toBe('imported')
    expect(view.library.recognitionStatus).toMatchObject({
      message: PDF_OCR_INTERRUPTED,
      documentUrl: pdf.url,
    })
    await act(() => view.library.dismissDocumentImportStatus())
    expect(view.library.documentImport).toMatchObject({
      format: 'pdf-ocr',
      message: PDF_OCR_INTERRUPTED,
      documentUrl: pdf.url,
      recognitionEngine: 'myna',
    })
    await act(() => view.library.dismissDocumentImportStatus())
    expect(uploads.discardUploadedPdfRecognition).not.toHaveBeenCalled()
    expect(localStorage.getItem(marker)).toContain('interrupted-attempt')
    vi.mocked(uploads.discardUploadedPdfRecognition).mockRejectedValueOnce(new Error('busy'))
    await act(() => view.library.discardRecognition())
    expect(view.library.documentImport.discardFailed).toBe(true)
    expect(localStorage.getItem(marker)).toContain('interrupted-attempt')
    await act(() => view.library.discardRecognition())
    expect(uploads.discardUploadedPdfRecognition).toHaveBeenCalledWith(pdf.url, 'interrupted-attempt')
    expect(localStorage.getItem(marker)).toBeNull()
    expect(view.library.documentImport.status).toBe('idle')
  } finally {
    localStorage.removeItem(marker)
    await view.dispose()
  }
})

it('ignores an interrupted staged OCR attempt after a newer generation committed', async () => {
  const pdf = {
    ...document,
    id: 'abcdef',
    url: '/uploads/abcdef.pdf',
    sourceKind: 'pdf',
    ocrGeneration: 2,
  } as const
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([pdf])
  const marker = 'papercut.pdfRecognitionJob.v1'
  localStorage.setItem(marker, JSON.stringify({
    documentUrl: pdf.url,
    language: 'eng',
    engine: 'myna',
    attempt: 'superseded-attempt',
    generation: 1,
    sessionId: 'previous-session',
  }))
  const view = await mount()
  try {
    expect(view.library.documentImport.status).toBe('idle')
    expect(localStorage.getItem(marker)).toBeNull()
  } finally {
    localStorage.removeItem(marker)
    await view.dispose()
  }
})

it('explains native cancellation while copied PDFs finish and stops extraction separately', async () => {
  const indexing = deferred<uploads.UploadedDocumentBatchResult>()
  const stopped = {
    ...imported,
    cancelled: true,
  }
  vi.mocked(uploads.importDocumentPaths).mockResolvedValue(stopped)
  vi.mocked(indexImportedPdfs).mockReturnValue(indexing.promise)
  const view = await mount()
  try {
    const { operation } = await view.start()
    expect(view.library.documentImport.finishingSaved).toBe(true)
    await act(() => view.library.cancelDocumentBatch())
    expect(vi.mocked(indexImportedPdfs).mock.calls[0][1]?.signal?.aborted).toBe(true)
    expect(uploads.cancelDocumentBatch).not.toHaveBeenCalled()
    await act(async () => {
      indexing.resolve(stopped)
      await operation
    })
    expect(view.library.documentImport.status).toBe('cancelled')
  } finally {
    await view.dispose()
  }
})

it('keeps a notice during review and restarts its six seconds on release', async () => {
  vi.useFakeTimers()
  const view = await mount()
  try {
    vi.mocked(uploads.importPastedText).mockResolvedValue(document)
    await act(async () => {
      await view.library.importPastedText('Book', 'Text')
    })
    await act(() => view.library.setPausedNotice(view.library.documentImport))
    await act(async () => {
      vi.advanceTimersByTime(7000)
    })
    expect(view.library.documentImport.status).toBe('imported')
    await act(() => view.library.setPausedNotice(undefined))
    await act(async () => {
      vi.advanceTimersByTime(6000)
    })
    expect(view.library.documentImport.status).toBe('idle')
  } finally {
    vi.useRealTimers()
    await view.dispose()
  }
})

it.each(['scanDocument', 'importDocumentPhotos'] as const)('reveals saved OCR after %s defers recognition', async method => {
  const pending = {
    ...document,
    id: 'aa',
    url: '/uploads/aa.pdf',
    sourceKind: 'pdf',
    format: 'pdf',
    textStatus: 'recognition-required',
  } as const
  const scan = {
    ...pending,
    id: 'bb',
    url: '/uploads/bb.pdf',
    title: 'كتاب',
  }
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValueOnce([pending]).mockResolvedValue([pending, scan])
  vi.mocked(scanner[method]).mockResolvedValue({
    ...imported,
    imported: [scan],
  })
  const marker = 'papercut.pdfRecognitionJob.v1'
  localStorage.setItem(marker, JSON.stringify({
    documentUrl: pending.url,
    language: 'ara',
    attempt: 'pending',
    sessionId: 'previous-session',
  }))
  const view = await mount()
  try {
    await act(async () => {
      await view.library[method]({
        title: scan.title,
        recognitionLanguage: 'arabic',
      })
    })
    expect(view.library.documentImport.recognitionDeferred).toBe(true)
    expect(recognizePdfDocument).not.toHaveBeenCalled()
    await act(() => view.library.dismissDocumentImportStatus())
    expect(view.library.documentImport).toMatchObject({
      message: PDF_OCR_INTERRUPTED,
      documentUrl: pending.url,
      recognitionLanguage: 'ara',
    })
    expect(view.library.uploadedDocuments).toContainEqual(scan)
    expect(uploads.discardUploadedPdfRecognition).not.toHaveBeenCalled()
  } finally {
    localStorage.removeItem(marker)
    await view.dispose()
  }
})

it('protects interrupted pages from another PDF and resumes the original Arabic attempt', async () => {
  const pdf = {
    ...document,
    id: 'aa',
    url: '/uploads/aa.pdf',
    sourceKind: 'pdf',
    ocrGeneration: 2,
  } as const
  const other = {
    ...pdf,
    id: 'bb',
    url: '/uploads/bb.pdf',
  }
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([pdf, other])
  const marker = 'papercut.pdfRecognitionJob.v1'
  localStorage.setItem(marker, JSON.stringify({
    documentUrl: pdf.url,
    language: 'ara',
    engine: 'tesseract',
    attempt: 'saved-page-job',
    generation: 2,
    sessionId: 'previous-session',
  }))
  vi.mocked(recognizePdfDocument).mockResolvedValue({
    document: pdf,
    issues: {
      failedPages: [],
      lowConfidencePages: [],
      unrecognizedPages: [],
    },
  })
  const view = await mount()
  try {
    await act(async () => {
      expect(await view.library.recognizeDocumentText(other.url)).toBe(false)
    })
    expect(uploads.discardUploadedPdfRecognition).not.toHaveBeenCalled()
    expect(view.library.documentImport.message).toBe(PDF_OCR_INTERRUPTED)
    await act(async () => {
      expect(await view.library.recognizeDocumentText(pdf.url, 'eng', {
        failedPages: [1],
        lowConfidencePages: [],
        unrecognizedPages: [],
      })).toBe(false)
    })
    expect(recognizePdfDocument).not.toHaveBeenCalled()
    const resume = () => view.library.recognizeDocumentText(pdf.url, 'ara', undefined, 'tesseract', 'resume')
    vi.mocked(recognizePdfDocument).mockRejectedValueOnce(new Error('database locked'))
    await act(async () => {
      expect(await resume()).toBe(false)
    })
    expect(localStorage.getItem(marker)).toContain('saved-page-job')
    expect(view.library.recognitionStatus).toMatchObject({
      message: PDF_OCR_INTERRUPTED,
      resumeFailed: true,
    })
    vi.mocked(recognizePdfDocument).mockImplementationOnce(async (_document, _language, options) => {
      options?.onStarted?.()
      options?.onInterrupted?.(options.attempt!)
      throw new Error('page storage unavailable')
    })
    await act(async () => {
      expect(await resume()).toBe(false)
    })
    expect(view.library.recognitionStatus).toMatchObject({
      message: PDF_OCR_INTERRUPTED,
      resumeFailed: true,
    })
    vi.mocked(recognizePdfDocument).mockClear()
    await act(async () => {
      expect(await resume()).toBe(true)
    })
    expect(recognizePdfDocument).toHaveBeenCalledExactlyOnceWith(pdf, 'ara', expect.objectContaining({ attempt: 'saved-page-job' }))
    expect(localStorage.getItem(marker)).toBeNull()
    // A stale Resume action must never start a fresh full-document pass.
    await act(async () => {
      expect(await resume()).toBe(false)
    })
    expect(recognizePdfDocument).toHaveBeenCalledOnce()
  } finally {
    localStorage.removeItem(marker)
    await view.dispose()
  }
})

it('keeps a camera PDF that finishes copying after Stop and skips automatic OCR', async () => {
  const native = deferred<uploads.UploadedDocumentBatchResult>()
  const scan = {
    ...document,
    id: 'aa',
    url: '/uploads/aa.pdf',
    sourceKind: 'pdf',
    format: 'pdf',
    textStatus: 'recognition-required',
  } as const
  vi.mocked(scanner.scanDocument).mockReturnValue(native.promise)
  vi.mocked(uploads.cancelDocumentBatch).mockResolvedValue(true)
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValueOnce([]).mockResolvedValue([scan])
  const view = await mount()
  try {
    let operation!: ReturnType<typeof view.library.scanDocument>
    await act(async () => {
      operation = view.library.scanDocument({
        title: 'كتاب',
        recognitionLanguage: 'arabic',
      })
    })
    await act(() => view.library.cancelDocumentBatch())
    expect(uploads.cancelDocumentBatch).toHaveBeenCalledOnce()
    await act(async () => {
      native.resolve({
        ...imported,
        selected: 1,
        imported: [scan],
      })
      await operation
    })
    expect(view.library.documentImport).toMatchObject({
      status: 'imported',
      format: 'scan',
      batchResult: { imported: [scan] },
    })
    expect(view.library.uploadedDocuments).toContainEqual(scan)
    expect(recognizePdfDocument).not.toHaveBeenCalled()
  } finally {
    await view.dispose()
  }
})

it.each(['cancel', 'no text', 'read failure'])('handles %s when the resumed OCR marker cannot be updated', async outcome => {
  const pdf = {
    ...document,
    id: 'aa',
    url: '/uploads/aa.pdf',
    sourceKind: 'pdf',
    ocrGeneration: 2,
  } as const
  vi.mocked(uploads.listUploadedDocuments).mockResolvedValue([pdf])
  const marker = 'papercut.pdfRecognitionJob.v1'
  localStorage.setItem(marker, JSON.stringify({
    documentUrl: pdf.url,
    language: 'ara',
    attempt: 'saved',
    generation: 2,
    sessionId: 'previous',
  }))
  const view = await mount()
  const write = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new DOMException('Storage full', 'QuotaExceededError')
  })
  try {
    vi.mocked(recognizePdfDocument).mockImplementationOnce(async (_document, _language, options) => {
      options?.onStarted?.()
      if (outcome === 'cancel') {
        await view.library.cancelDocumentBatch()
        throw new DOMException('Cancelled', 'AbortError')
      }
      if (outcome === 'no text') {
        throw new PdfRecognitionNoTextError({
          failedPages: [],
          lowConfidencePages: [],
          unrecognizedPages: [1],
        })
      }
      options?.onInterrupted?.('saved')
      throw new Error('read failure')
    })
    await act(async () => {
      await view.library.recognizeDocumentText(pdf.url, 'ara', undefined, 'tesseract', 'resume')
    })
    expect(write).toHaveBeenCalled()
    if (outcome === 'read failure') {
      expect(view.library.recognitionStatus.message).toBe(PDF_OCR_INTERRUPTED)
      expect(localStorage.getItem(marker)).toContain('saved')
    } else {
      expect(localStorage.getItem(marker)).toBeNull()
      expect(view.library.recognitionStatus.status).toBe(outcome === 'cancel' ? 'cancelled' : 'error')
      expect(view.library.recognitionStatus.message).toBe(outcome === 'cancel' ? undefined : PDF_OCR_NO_TEXT)
    }
  } finally {
    write.mockRestore()
    localStorage.removeItem(marker)
    await view.dispose()
  }
})
