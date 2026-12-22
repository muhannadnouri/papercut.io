import type {
  ComponentProps,
  ReactNode,
} from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import {
  describe,
  expect,
  it,
  vi,
} from 'vitest'
import type { UploadedDocument } from '../../uploads/DocumentUploads'
import { libraryNoticeTone } from '../../hooks/libraryOperationStatus'
import { LibraryTab } from './LibraryTab'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, options?: { count?: number }) => options?.count === undefined
      ? key : `${key}:${options.count}`,
  }),
  Trans: () => null,
}))

vi.mock('../../i18n', () => ({ currentAppLocale: () => 'en' }))

vi.mock('../DocumentsPanel/DocumentsPanel', () => ({
  DocumentsPanel: ({ importStatuses }: {
    importStatuses: Array<{ message: ReactNode }>
  }) => <div>{importStatuses.map((status, index) => <div key={index}>{status.message}</div>)}</div>,
}))

/** Render the actual batch outcome through its normal Library entry point. */
function imported(documents: UploadedDocument[], status?: ComponentProps<typeof LibraryTab>['documentImport']) {
  const documentImport: ComponentProps<typeof LibraryTab>['documentImport'] = status ?? {
    status: 'imported',
    format: 'batch',
    batchResult: {
      selected: documents.length,
      processed: documents.length,
      imported: documents,
      alreadyInLibrary: [],
      failures: [],
      cancelled: false,
    },
  }
  const props: ComponentProps<typeof LibraryTab> = {
    allDocuments: [],
    audioSavedOnly: false,
    bookmarkedDocumentUrls: new Set(),
    collapsedAuthors: new Set(),
    docFilterLower: '',
    documentFilter: '',
    documentImport,
    noticeTone: libraryNoticeTone(documentImport),
    documentScannerSupported: false,
    documentPhotoImportSupported: false,
    documentOpening: false,
    documentsLoading: false,
    groupedDocs: [],
    libraryOrganization: {
      folders: [],
      documentLocations: [],
    },
    savedAudiobookDocumentUrls: new Set(),
    showDocuments: false,
    onAudioSavedOnlyChange: () => undefined,
    onCreateLibraryFolder: () => undefined,
    onDeleteDocument: () => undefined,
    onDeleteDocuments: async () => null,
    onDeleteLibraryFolder: async () => null,
    onDiscardRecognition: async () => undefined,
    onNoticePause: () => undefined,
    onDismissDocumentImportStatus: () => undefined,
    onFilterChange: () => undefined,
    onCancelDocumentBatch: () => undefined,
    onImportDocumentBatch: () => undefined,
    onImportDocumentFolder: () => undefined,
    onImportDocumentPaths: () => undefined,
    onImportDocumentPhotos: () => undefined,
    onImportPastedText: async () => undefined,
    onScanDocument: () => undefined,
    operationBusy: false,
    manageEditorOpen: false,
    onManageEditorOpenChange: () => undefined,
    onMoveLibraryItems: () => undefined,
    onRecognizeDocument: () => undefined,
    onRenameLibraryFolder: () => undefined,
    onToggleAuthor: () => undefined,
    onToggleShow: () => undefined,
    onUpdateDocumentTitle: async () => undefined,
    onViewAudiobooks: () => undefined,
    onViewDocument: () => undefined,
  }
  return renderToStaticMarkup(<LibraryTab {...props} />)
}

function document(id: string, warnings?: string[]): UploadedDocument {
  return {
    id,
    url: `/uploads/${id}.html`,
    title: `Document ${id}`,
    format: 'html',
    sourceKind: 'html',
    importedAtMs: 0,
    bytes: 12,
    sections: 1,
    textStatus: 'ready',
    ...(warnings && {
      sourceFormatting: {
        policy: 'source-emphasis-v1',
        warnings,
      },
    }),
  }
}

describe('source-formatting import warnings', () => {
  it('distinguishes styling limitations from image issues and renders filenames as text', () => {
    const source = document('source', ['unread-stylesheet', 'unsupported-value'])
    source.originalFileName = '<script>alert(1)</script>.html'
    source.importImageWarnings = { missing: 1 }
    const html = imported([source])

    expect(html).toContain('library.status.sourceFormattingWarnings')
    expect(html).toContain('library.status.sourceFormattingWarning')
    expect(html).toContain('imageIssues.summary:1')
    expect(html).toContain('<details class="document-batch-failures">')
    expect(html).toContain('&lt;script&gt;alert(1)&lt;/script&gt;.html')
    expect(html).not.toContain('<script>')
    expect(html).not.toContain('unread-stylesheet')
    expect(html).not.toContain('unsupported-value')
  })

  it('does not warn for complete reports or legacy imports without evidence', () => {
    const html = imported([document('complete', []), document('legacy')])
    expect(html).not.toContain('library.status.sourceFormattingWarning')
  })

  it('bounds the affected-file list and reports the omitted file count', () => {
    const documents = Array.from({ length: 11 }, (_, index) =>
      document(`affected-${index}`, ['node-work-limit']))
    const html = imported([...documents, document('complete', [])])
    expect(html.match(/<li>/g)).toHaveLength(10)
    expect(html).toContain('Document affected-9')
    expect(html).not.toContain('Document affected-10')
    expect(html).toContain('library.status.sourceFormattingMore:1')
    expect(html).not.toContain('Document complete')
  })
})

describe('Library progress', () => {
  it.each([
    ['batch', 'preparingBatch'],
    ['drop', 'preparingDrop'],
    ['open', 'preparingOpen'],
    ['folder', 'preparingFolder'],
    ['scan', 'capturingPages'],
    ['photos', 'preparingPhotos'],
  ] as const)('identifies the %s source before counts arrive', (format, label) => {
    const html = imported([], {
      status: 'importing',
      format,
    })
    expect(html).toContain('library.status.' + label)
    expect(html).not.toContain('role="progressbar"')
  })

  it('uses one meter for files, then identifies PDF and page progress without resetting it', () => {
    const batchProgress = {
      phase: 'importing',
      total: 3,
      processed: 2,
      imported: 2,
      alreadyInLibrary: 0,
      failed: 0,
      fileName: 'كتاب.pdf',
    } as const
    const active = {
      status: 'importing',
      format: 'batch',
      batchProgress,
    } as const
    const html = imported([], active)
    expect(html).toContain('aria-valuenow="2"')
    expect(html).toContain('data-progress-sweeping')
    expect(html).not.toContain('document-batch-spinner')
    const pdf = imported([], {
      ...active,
      finishingSaved: true,
      batchProgress: {
        ...batchProgress,
        stage: 'extractingPdfText',
        pdf: {
          current: 1,
          total: 3,
          page: 8,
          pages: 45,
        },
      },
    })
    expect(pdf).toContain('library.status.pdfProgress')
    expect(pdf).toContain('library.status.pageProgress')
    expect(pdf).toContain('library.status.finishingSaved')
    expect(pdf).toContain('<bdi>كتاب.pdf</bdi>')
    expect(pdf).not.toContain('role="progressbar"')
    expect(imported([], {
      ...active,
      refreshing: true,
    })).not.toContain('job-cancel-button')
  })

  it('confirms removal of a folder containing no documents', () => {
    const html = imported([], {
      status: 'deleted',
      format: 'delete-batch',
      deletingFolder: true,
      deleteResult: {
        selected: 0,
        processed: 0,
        deleted: [],
        failures: [],
        bytesFreed: 0,
      },
    })
    expect(html).toContain('library.status.folderDeleted')
    expect(html).not.toContain('library.status.deleteBatchComplete')
  })

  it('only shows a meter for multi-document deletion', () => {
    const active = {
      status: 'deleting',
      format: 'delete-batch',
    } as const
    const progress = {
      phase: 'deleting',
      total: 1,
      processed: 0,
      failed: 0,
      deleted: 0,
    } as const
    const html = imported([], {
      ...active,
      deleteProgress: progress,
    })
    expect(html).toContain('library.status.deleteSingle')
    expect(html).not.toContain('role="progressbar"')
    expect(imported([], {
      ...active,
      deleteProgress: {
        ...progress,
        total: 4,
      },
    })).toContain('aria-valuemax="4"')
  })
})

it('uses the same Library status placeholders in every locale', () => {
  const resources = import.meta.glob<{ library: { status: Record<string, unknown> } }>(
    '../../i18n/locales/*.json', {
      eager: true,
      import: 'default',
    },
  )
  const english = resources['../../i18n/locales/en.json'].library.status
  const placeholders = (value: unknown) => JSON.stringify(value).match(/{{[^}]+}}/g)?.sort() ?? []
  for (const [locale, resource] of Object.entries(resources)) {
    for (const [key, message] of Object.entries(resource.library.status)) {
      expect(placeholders(message), locale + ' ' + key).toEqual(placeholders(english[key]))
    }
  }
})
