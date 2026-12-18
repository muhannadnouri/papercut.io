// @vitest-environment jsdom
import {
  act,
  useLayoutEffect,
} from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { useSavedAudiobookActions } from './useSavedAudiobookActions'
import {
  deleteNativeAudiobook,
  importNativeAudiobook,
} from '../api/nativeTts'
import { listUploadedDocuments } from '../../uploads/DocumentUploads'

vi.mock('../api/nativeTts', async importOriginal => ({
  ...await importOriginal<typeof import('../api/nativeTts')>(),
  deleteNativeAudiobook: vi.fn(),
  importNativeAudiobook: vi.fn(),
}))
vi.mock('../../uploads/DocumentUploads', async importOriginal => ({
  ...await importOriginal<typeof import('../../uploads/DocumentUploads')>(),
  listUploadedDocuments: vi.fn(),
}))

const book = {
  documentUrl: '/uploads/book.pdf',
  title: 'Test book',
  sourceKind: 'pdf',
  modelId: 'kokoro',
  textPreprocessor: 'none',
  voice: 'af_heart',
  speed: 1,
  dtype: 'fp32',
  chunks: 1,
  audioDurationSec: 1,
  wavBytes: 1024,
} as const
const installedAudio = {
  audiobookId: 'test-installed-id',
  rollbackToken: 'new-install',
}

it.each(['success', 'refresh', 'reused audio', 'new audio'] as const)('handles PDF audiobook import with %s', async scenario => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.mocked(deleteNativeAudiobook).mockReset().mockResolvedValue({
    deletedAudio: true,
    deletedUserUpload: false,
    bytesFreed: 1024,
  })
  vi.mocked(importNativeAudiobook).mockResolvedValue(scenario === 'new audio' ? {
    ...book,
    installedAudio,
  } : book)
  const refreshLibrary = vi.fn()
  if (scenario === 'refresh') {
    refreshLibrary.mockRejectedValue(new Error('Folder list unavailable'))
  }
  const refreshAudio = vi.fn()
  const onImported = vi.fn()
  const openDocument = vi.fn()
  if (scenario === 'refresh' || scenario === 'success') {
    vi.mocked(listUploadedDocuments).mockResolvedValue([{
      id: 'book',
      url: book.documentUrl,
      title: book.title,
      format: 'pdf',
      sourceKind: 'pdf',
      sections: 1,
      bytes: 1024,
      importedAtMs: 1,
      textStatus: 'ready',
    }])
  } else {
    vi.mocked(listUploadedDocuments).mockResolvedValue([])
  }
  const root = createRoot(document.createElement('div'))
  let actions!: ReturnType<typeof useSavedAudiobookActions>
  function Test() {
    const current = useSavedAudiobookActions({
      refreshSavedAudiobooks: refreshAudio,
      onUserUploadsChanged: vi.fn(),
      onUploadedDocumentsChanged: refreshLibrary,
    })
    useLayoutEffect(() => {
      actions = current
    }, [current])
    return null
  }
  try {
    await act(() => root.render(<Test />))
    await act(async () => actions.importSaved(openDocument, onImported))
    if (scenario === 'success') {
      expect(onImported).toHaveBeenCalledWith(book)
      expect(onImported).toHaveBeenCalledBefore(openDocument)
      expect(openDocument).toHaveBeenCalledWith(book.documentUrl)
      expect(actions.noticeState?.status).toBe('success')
    } else if (scenario === 'refresh') {
      expect(refreshAudio).toHaveBeenCalledOnce()
      expect(onImported).not.toHaveBeenCalled()
      expect(actions.noticeState).toMatchObject({
        status: 'success',
        message: expect.stringContaining('the Library view couldn’t refresh'),
      })
      expect(openDocument).not.toHaveBeenCalled()
    } else {
      expect(refreshLibrary).not.toHaveBeenCalled()
      expect(actions.noticeState?.status).toBe('error')
    }
    if (scenario === 'new audio') {
      expect(deleteNativeAudiobook).toHaveBeenCalledWith({
        audiobookId: installedAudio.audiobookId,
        onlyIfImportToken: installedAudio.rollbackToken,
        documentUrl: book.documentUrl,
        deleteUserUpload: false,
      })
    } else {
      expect(deleteNativeAudiobook).not.toHaveBeenCalled()
    }
  } finally {
    await act(() => root.unmount())
    vi.unstubAllGlobals()
  }
})

it('cleans up the player after a committed audiobook deletion even when refresh fails', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.mocked(deleteNativeAudiobook).mockResolvedValue({
    deletedAudio: true,
    deletedUserUpload: false,
    bytesFreed: 1024,
  })
  const root = createRoot(document.createElement('div'))
  const onDeleted = vi.fn()
  const onUserUploadsChanged = vi.fn()
  const refreshSavedAudiobooks = vi.fn().mockRejectedValue(new Error('Read failed'))
  let actions!: ReturnType<typeof useSavedAudiobookActions>
  function Test() {
    const current = useSavedAudiobookActions({
      refreshSavedAudiobooks,
      onUserUploadsChanged,
      onUploadedDocumentsChanged: vi.fn(),
    })
    useLayoutEffect(() => {
      actions = current
    }, [current])
    return null
  }
  try {
    await act(() => root.render(<Test />))
    await act(async () => actions.deleteSaved({
      ...book,
      id: 'saved-book',
      savedAt: 123,
    }, onDeleted))
    expect(onDeleted).toHaveBeenCalledWith(false)
    expect(onUserUploadsChanged).toHaveBeenCalledOnce()
    expect(actions.noticeState).toMatchObject({
      status: 'success',
      message: expect.stringContaining('Library view couldn’t refresh'),
    })
  } finally {
    await act(() => root.unmount())
    vi.unstubAllGlobals()
  }
})
