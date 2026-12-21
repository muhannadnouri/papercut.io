import {
  useCallback,
  useState,
} from 'react'
import i18n from '../../i18n'
import { useActionNotice } from '../../hooks/useActionNotice'
import {
  deleteNativeAudiobook,
  exportNativeAudiobook,
  importNativeAudiobook,
  importNativeAudiobookFrom,
  type NativeAudiobookExportFormat,
  type NativeAudiobookImportResult,
} from '../api/nativeTts'
import { indexImportedPdfs } from '../../pdf/pdfImport'
import {
  listUploadedDocuments,
  type UploadedDocumentBatchResult,
} from '../../uploads/DocumentUploads'
import type { SavedAudiobookRecord } from '../storage/AudiobookLibrary'
import {
  isUserUploadUrl,
  removeUserUpload,
  upsertUserUpload,
} from '../storage/UserUploads'
import type {
  TtsChunk,
  TtsDtype,
} from '../types'
import {
  isNativeTtsCancellation,
  nativeTtsErrorMessage,
} from '../utils/errors'
import {
  formatAudiobookExportMessage,
  formatStorageSize,
} from '../utils/format'

type ExportState = { id: string;
  status: 'exporting';
  message: string }
type DeleteState = { id: string;
  status: 'deleting';
  message: string }
type ImportState = { status: 'idle' | 'importing';
  message: string }
type ExportPreparation = { chunks: TtsChunk[];
  sourceHtml?: string }

interface SavedAudiobookActionsOptions {
  refreshSavedAudiobooks: () => void | Promise<void>
  onUserUploadsChanged: () => void
  onUploadedDocumentsChanged: () => void | Promise<void>
}

const IDLE_IMPORT_STATE: ImportState = {
  status: 'idle',
  message: '',
}

/** Owns native saved-audiobook mutations and their transient UI state. */
export function useSavedAudiobookActions({
  refreshSavedAudiobooks,
  onUserUploadsChanged,
  onUploadedDocumentsChanged,
}: SavedAudiobookActionsOptions) {
  const [exportState, setExportState] = useState<ExportState | null>(null)
  const [deleteState, setDeleteState] = useState<DeleteState | null>(null)
  const [importState, setImportState] = useState<ImportState>(IDLE_IMPORT_STATE)
  const { noticeState, dismissNotice, showNotice } = useActionNotice()

  const exportSaved = useCallback(async (
    record: SavedAudiobookRecord,
    exportFormat: NativeAudiobookExportFormat,
    prepare: () => Promise<ExportPreparation>,
  ) => {
    dismissNotice()
    setExportState({
      id: record.id,
      status: 'exporting',
      message: exportFormat === 'wav'
        ? i18n.t('tts.audiobooks.exportingWav')
        : i18n.t('tts.audiobooks.exportingBundle'),
    })
    try {
      const { chunks, sourceHtml } = await prepare()
      const result = await exportNativeAudiobook({
        documentUrl: record.documentUrl,
        title: record.title,
        sourceHtml,
        chunks,
        options: {
          modelId: record.modelId,
          textPreprocessor: record.textPreprocessor,
          voice: record.voice,
          speed: record.speed,
          dtype: record.dtype as TtsDtype,
          silmaNfeStep: record.silmaNfeStep,
        },
        exportFormat,
      })
      setExportState(null)
      showNotice({
        status: 'success',
        message: formatAudiobookExportMessage(i18n.t, result.path, exportFormat),
      })
    } catch (error) {
      const cancelled = isNativeTtsCancellation(error)
      setExportState(null)
      showNotice({
        status: cancelled ? 'cancelled' : 'error',
        message: cancelled
          ? i18n.t('tts.audiobooks.exportCancelled')
          : nativeTtsErrorMessage(error),
      })
    }
  }, [dismissNotice, showNotice])

  const deleteSaved = useCallback(async (
    record: SavedAudiobookRecord,
    onDeleted: (deleteUserUpload: boolean) => void | Promise<void>,
  ) => {
    const deleteUserUpload = isUserUploadUrl(record.documentUrl)
    setDeleteState({
      id: record.id,
      status: 'deleting',
      message: i18n.t('tts.audiobooks.deletingAction'),
    })
    try {
      const result = await deleteNativeAudiobook({
        audiobookId: record.id,
        documentUrl: record.documentUrl,
        deleteUserUpload,
      })
      // Player and reader cleanup must still run if the registry read fails.
      const followUp = await Promise.allSettled([
        Promise.resolve().then(() => {
          if (deleteUserUpload) {
            removeUserUpload(record.documentUrl)
          }
          onUserUploadsChanged()
        }),
        Promise.resolve().then(() => onDeleted(deleteUserUpload)),
        Promise.resolve().then(refreshSavedAudiobooks),
      ])
      const refreshFailed = followUp.some(update => update.status === 'rejected')
      const storage = formatStorageSize(result.bytesFreed)
      const deletedMessage = storage
        ? i18n.t('tts.audiobooks.deletedWithStorage', { storage })
        : i18n.t('tts.audiobooks.deleted')
      setDeleteState(null)
      showNotice({
        status: 'success',
        message: refreshFailed ? `${deletedMessage} ${i18n.t('library.status.refreshFailed')}` : deletedMessage,
      })
    } catch (error) {
      setDeleteState(null)
      showNotice({
        status: 'error',
        message: nativeTtsErrorMessage(error),
      })
    }
  }, [onUserUploadsChanged, refreshSavedAudiobooks, showNotice])

  const importSaved = useCallback(async (
    openDocument: ((url: string) => Promise<void>) | undefined,
    onImported: (result: NativeAudiobookImportResult) => void | Promise<void>,
    source?: string,
  ) => {
    dismissNotice()
    setImportState({
      status: 'importing',
      message: i18n.t('tts.audiobooks.importingAction'),
    })
    try {
      const result = await (source
        ? importNativeAudiobookFrom(source)
        : importNativeAudiobook())
      if (result.sourceKind === 'pdf') {
        try {
          const document = (await listUploadedDocuments())
            .find((item) => item.url === result.documentUrl)
          if (!document) {
            throw new Error('Imported audiobook PDF is missing from the library')
          }
          const indexed = await indexImportedPdfs({
            selected: 1,
            processed: 1,
            imported: [document],
            alreadyInLibrary: [],
            failures: [],
            cancelled: false,
          } satisfies UploadedDocumentBatchResult)
          if (indexed.failures.length > 0 || indexed.imported.length !== 1) {
            throw new Error(indexed.failures[0]?.error ?? 'Imported audiobook PDF could not be indexed')
          }
        } catch (error) {
          // Re-import may reuse an existing recording, which this attempt does not own.
          if (result.installedAudio) {
            await deleteNativeAudiobook({
              audiobookId: result.installedAudio.audiobookId,
              onlyIfImportToken: result.installedAudio.rollbackToken,
              documentUrl: result.documentUrl,
              deleteUserUpload: false,
            }).catch(() => undefined)
          }
          throw error
        }
      } else {
        upsertUserUpload({
          url: result.documentUrl,
          title: result.title,
          modelId: result.modelId,
          textPreprocessor: result.textPreprocessor,
          voice: result.voice,
          speed: result.speed,
          dtype: result.dtype,
          silmaNfeStep: result.silmaNfeStep,
          chunks: result.chunks,
          audioDurationSec: result.audioDurationSec,
          wavBytes: result.wavBytes,
        })
        onUserUploadsChanged()
      }
      const followUp = await Promise.allSettled([
        Promise.resolve().then(refreshSavedAudiobooks),
        ...(result.sourceKind === 'pdf' ? [Promise.resolve().then(onUploadedDocumentsChanged)] : []),
      ])
      const refreshFailed = followUp.some(update => update.status === 'rejected')
      setImportState(IDLE_IMPORT_STATE)
      showNotice({
        status: 'success',
        message: i18n.t(refreshFailed ? 'tts.audiobooks.importedRefreshFailed' : 'tts.audiobooks.imported', { title: result.title }),
      })
      if (refreshFailed || !openDocument) {
        return
      }
      try {
        await onImported(result)
        await openDocument(result.documentUrl)
      } catch (error) {
        showNotice({
          status: 'error',
          message: i18n.t('reader.unableToOpen') + ' ' + nativeTtsErrorMessage(error),
        })
      }
    } catch (error) {
      const cancelled = isNativeTtsCancellation(error)
      setImportState(IDLE_IMPORT_STATE)
      showNotice({
        status: cancelled ? 'cancelled' : 'error',
        message: cancelled
          ? i18n.t('tts.audiobooks.importCancelled')
          : nativeTtsErrorMessage(error),
      })
    }
  }, [dismissNotice, onUploadedDocumentsChanged, onUserUploadsChanged, refreshSavedAudiobooks, showNotice])

  const actionMessage = importState.status === 'importing'
    ? importState.message || i18n.t('tts.audiobooks.importingAction')
    : exportState?.message
      ? exportState.message + '...'
      : deleteState?.message
        ? deleteState.message + '...'
        : ''

  return {
    actionBusy: Boolean(actionMessage),
    actionMessage,
    deleteState,
    dismissNotice,
    exportSaved,
    exportState,
    importSaved,
    importState,
    deleteSaved,
    noticeState,
  }
}
