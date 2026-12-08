import { isMobileUserAgent } from '../../utils/platform'

export const HY_MT3_MODEL_ID = 'hy-mt3-7b-q4-k-m'
const modelNames = new Map<string, string>([
  [HY_MT3_MODEL_ID, 'Hy-MT3 7B Q4_K_M'],
  ['hy-mt3-7b-q8-0', 'Hy-MT3 7B Q8_0'],
  ['hy-mt3-1.8b-q4-k-m', 'Hy-MT3 1.8B Q4_K_M'],
])

// Drafts can open before the native catalog loads, including after the weights are removed.
export function translationModelName(id: string): string {
  return modelNames.get(id) ?? id
}

export interface TranslationCapabilities {
  available: boolean
  backend: string
  reason: string
  platform: string
  defaultQualityMode: string
  models: TranslationModelInfo[]
}

const TRANSLATION_MODEL_INSTALL_PROGRESS_EVENT = 'translation-model-install-progress'
const TRANSLATION_PROGRESS_EVENT = 'translation-progress'

export interface TranslationModelInfo {
  id: string
  available: boolean
  name: string
  engine: string
  tier: string
  manifestState: string
  sourceLanguages: string[]
  targetLanguages: string[]
  defaultQualityMode: string
  recommendedPlatforms: string[]
  licenseNotes: string
  downloadBytes?: number
  sizeNotes: string
  notes: string
}

export interface TranslationModelStatus {
  modelId: string
  installed: boolean
  /** Missing on older backends; verified installations still imply stored files. */
  hasStoredFiles?: boolean
  installing: boolean
  modelDir?: string | null
  sourceUrl: string
  sourceLabel: string
  archiveBytes: number
  installedBytes: number
  sha256: string
  message: string
}

export interface TranslationModelInstallProgress {
  modelId: string
  status: string
  message: string
  downloadedBytes: number
  totalBytes: number
  percent: number
}

export interface TranslationModelInstallResult {
  modelId: string
  modelDir: string
  bytes: number
}

export interface TranslationModelRemoveResult {
  modelId: string
  removed: boolean
  bytesFreed: number
}

export interface TranslationHardware {
  gpuName: string | null
  supportsTwoPassages: boolean
}

export async function getTranslationHardware(): Promise<TranslationHardware> {
  if (!isNativeTranslationRuntime()) throw unavailableError()
  return invokeTranslation<TranslationHardware>('get_translation_hardware')
}

export interface TranslationStartRequest {
  resume?: boolean
  retryVariantId?: string
  hardwareAcceleration?: boolean
  twoPassages?: boolean
  jobId?: string
  documentUrl: string
  sourceLanguage: string
  targetLanguage: string
  modelId: string
  qualityMode: string
}

export interface TranslationCheckpoint {
  request: TranslationStartRequest
  title: string
  completed: number
  total: number
}

export interface TranslationStartResult {
  documentUrl?: string
  preKeptFragments?: number
  translatedPassages?: number
  retainedOriginals?: number
  jobId: string
  status: string
  message: string
}

export interface PassageReview {
  id: number
  original: LiveDraftBlock
  english: LiveDraftBlock
}

export function decidePassageReview(jobId: string, reviewId: number, useEnglish: boolean) {
  return invokeTranslation<void>('translation_review_decide', { jobId, reviewId, useEnglish })
}

export interface TranslationJobProgress {
  review?: PassageReview
  liveDraftBlocks?: number
  preKeptFragments?: number
  translatedPassages?: number
  retainedOriginals?: number
  device?: string
  jobId: string
  status: string
  message: string
  modelId: string
  elapsedMs: number
  completedSegments: number
  totalSegments: number
  percent: number
}

export interface LiveDraftBlock {
  sectionOrdinal: number | null
  headingLevel?: number
  readerPassagePath: string
  language: string
  retained: boolean
  retentionReason?: 'unsupported-source' | 'protected-destination' | 'input-limit' | 'output-limit'
    | 'invalid-draft' | 'reference-label' | 'formatting' | 'timed-out'
  simplifiedFormatting?: boolean
  formattingReview: boolean
  runs: {
    text: string
    bold: boolean
    italic: boolean
    href?: string
    small: boolean
    code?: boolean
    strikethrough?: boolean
    underline?: boolean
    superscript: boolean
  }[]
}

/** The native job owns the full draft until completion or cancellation. */
export function getLiveDraftPage(jobId: string, offset: number, limit: number) {
  return invokeTranslation<{ blocks: LiveDraftBlock[]; total: number }>('translation_live_draft_page', {
    jobId,
    offset,
    limit,
  })
}

export interface TranslatedDocumentInfo {
  translatedPassages?: number | null
  qualityMode?: string
  retainedOriginals?: number
  retryableOriginals?: number | null
  id: string
  documentUrl: string
  sourceDocumentUrl: string
  title: string
  sourceLanguage: string
  targetLanguage: string
  modelId: string
  status: string
  createdAtMs: number
  updatedAtMs: number
}

export interface TranslationDeleteResult {
  id: string
  deleted: boolean
  bytesFreed: number
  message: string
}

let capabilitiesPromise: Promise<TranslationCapabilities> | null = null

export class TranslationError extends Error {
  readonly code: string

  // Keep the native error code available for localization and cancellation handling.
  constructor(code: string, message: string) {
    super(message)
    this.name = 'TranslationError'
    this.code = code
  }
}

// Gate IPC on the Tauri bridge because the same UI also runs in a browser.
export function isNativeTranslationRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export interface ParagraphPreviewRun {
  link?: { id: number; href: string }
  strikethrough?: boolean
  underline?: boolean
  superscript?: boolean
  small?: boolean
  text: string
  bold: boolean
  italic: boolean
}

export interface ParagraphPreviewResult {
  source: ParagraphPreviewRun[]
  translation: ParagraphPreviewRun[]
  formattingPreserved: boolean
}

// Probe desktop preview support so older builds can omit the reader action.
export async function paragraphPreviewEnabled(): Promise<boolean> {
  if (!isNativeTranslationRuntime() || isMobileUserAgent()) return false
  return invokeTranslation<boolean>('paragraph_translation_preview_enabled').catch(() => false)
}

// Send the reader selection and optional section hint to the native preview command.
export async function previewTranslationParagraph(request: {
  documentUrl: string
  paragraphText: string
  sectionOrdinal?: number
  sourceLanguage: 'es' | 'fr'
}): Promise<ParagraphPreviewResult> {
  return invokeTranslation<ParagraphPreviewResult>('preview_translation_paragraph', request)
}

// Discard the cached probe so the next caller checks the runtime again.
export function resetTranslationCapabilities(): void {
  capabilitiesPromise = null
}

// Share the in-flight capability probe across callers.
export async function getTranslationCapabilities(): Promise<TranslationCapabilities> {
  if (!capabilitiesPromise) capabilitiesPromise = loadTranslationCapabilities()
  return capabilitiesPromise
}

// Supply an empty catalog status when the browser has no native model store.
export async function getTranslationModelStatus(modelId: string): Promise<TranslationModelStatus> {
  if (!isNativeTranslationRuntime()) {
    return {
      modelId,
      installed: false,
      installing: false,
      modelDir: null,
      sourceUrl: '',
      sourceLabel: 'Offline translation model catalog',
      archiveBytes: 0,
      installedBytes: 0,
      sha256: '',
      message: 'Offline translation is only available in a supported Papercut app.',
    }
  }
  return invokeTranslation<TranslationModelStatus>('translation_model_status', { request: { modelId } })
}

// Let the native installer resolve the catalog ID and verify the downloaded files.
export async function installTranslationModel(modelId: string): Promise<TranslationModelInstallResult> {
  if (!isNativeTranslationRuntime()) {
    throw unavailableError()
  }
  return invokeTranslation<TranslationModelInstallResult>('translation_install_model', { modelId })
}

// Ask native storage to remove files belonging to the selected catalog entry.
export async function removeTranslationModel(modelId: string): Promise<TranslationModelRemoveResult> {
  if (!isNativeTranslationRuntime()) {
    throw unavailableError()
  }
  return invokeTranslation<TranslationModelRemoveResult>('translation_remove_model', { modelId })
}

// Return an unsubscribe function even when the browser has no native install events.
export async function listenTranslationModelInstallProgress(
  handler: (progress: TranslationModelInstallProgress) => void,
): Promise<() => void> {
  if (!isNativeTranslationRuntime()) return () => {}
  const mod = await import('@tauri-apps/api/event')
  return mod.listen<TranslationModelInstallProgress>(TRANSLATION_MODEL_INSTALL_PROGRESS_EVENT, (event) => {
    handler(event.payload)
  })
}

// Forward native job progress with its job ID so the manager can filter late events.
export async function listenTranslationProgress(
  handler: (progress: TranslationJobProgress) => void,
): Promise<() => void> {
  if (!isNativeTranslationRuntime()) return () => {}
  const mod = await import('@tauri-apps/api/event')
  return mod.listen<TranslationJobProgress>(TRANSLATION_PROGRESS_EVENT, (event) => {
    handler(event.payload)
  }, { target: 'main' })
}

// The native runner owns the model and chooses its execution device.
export async function startTranslationJob(request: TranslationStartRequest): Promise<TranslationStartResult> {
  if (!isNativeTranslationRuntime()) {
    throw unavailableError()
  }
  return invokeTranslation<TranslationStartResult>('translation_start', { request })
}

// Target a single native job so a late cancellation cannot affect its successor.
export async function cancelTranslationJob(jobId: string): Promise<void> {
  if (!isNativeTranslationRuntime()) return
  await invokeTranslation('translation_cancel', { request: { jobId } })
}

export async function listTranslationCheckpoints(): Promise<TranslationCheckpoint[]> {
  if (!isNativeTranslationRuntime()) return []
  return invokeTranslation<TranslationCheckpoint[]>('list_translation_checkpoints')
}

export async function discardTranslationCheckpoint(request: TranslationStartRequest): Promise<void> {
  if (!isNativeTranslationRuntime()) throw unavailableError()
  await invokeTranslation('discard_translation_checkpoint', { request })
}

// Populate the saved list from native storage, including documents created by earlier versions.
export async function listTranslatedDocuments(): Promise<TranslatedDocumentInfo[]> {
  if (!isNativeTranslationRuntime()) return []
  return invokeTranslation<TranslatedDocumentInfo[]>('translation_list_documents')
}

// The native picker returns false when the user dismisses it.
export async function exportTranslationPair(id: string): Promise<boolean> {
  if (!isNativeTranslationRuntime() || isMobileUserAgent()) throw unavailableError()
  return invokeTranslation<boolean>('translation_export_pair', { id })
}

// Return the native deletion receipt so the panel can report the actual bytes freed.
export async function deleteTranslatedDocument(id: string): Promise<TranslationDeleteResult> {
  if (!isNativeTranslationRuntime()) {
    return {
      id,
      deleted: false,
      bytesFreed: 0,
      message: 'Offline translation is only available in a supported Papercut app.',
    }
  }
  return invokeTranslation<TranslationDeleteResult>('translation_delete_document', { request: { id } })
}

// Older native catalogs can still list engines this UI no longer offers.
async function loadTranslationCapabilities(): Promise<TranslationCapabilities> {
  if (!isNativeTranslationRuntime()) {
    return {
      available: false,
      backend: 'translation-unavailable',
      reason: 'Offline translation is only available in a supported Papercut app.',
      platform: 'browser',
      defaultQualityMode: 'balanced',
      models: [],
    }
  }

  try {
    const capabilities = await invokeTranslation<TranslationCapabilities>('translation_capabilities')
    const models = capabilities.models.filter(model => modelNames.has(model.id))
    return { ...capabilities, models, available: capabilities.available && models.some(model => model.available) }
  } catch (err) {
    return {
      available: false,
      backend: 'translation-unavailable',
      reason: err instanceof Error ? err.message : String(err),
      platform: 'unknown',
      defaultQualityMode: 'balanced',
      models: [],
    }
  }
}

// Load the IPC implementation lazily for the shared browser and native bundle.
async function loadTauriInvoke(): Promise<<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>> {
  const mod = await import('@tauri-apps/api/core')
  return mod.invoke
}

// Normalize command failures at the IPC boundary for every translation caller.
async function invokeTranslation<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    const invoke = await loadTauriInvoke()
    return await invoke<T>(command, args)
  } catch (error) {
    throw toTranslationError(error)
  }
}

// Give unavailable native operations a stable code for the shared error presenter.
function unavailableError(): TranslationError {
  return new TranslationError(
    'translation-unavailable',
    'Offline translation is only available in a supported Papercut app.',
  )
}

// Accept object errors from current Rust commands and plain strings from older builds.
function toTranslationError(error: unknown): TranslationError {
  if (error instanceof TranslationError) return error
  if (isTranslationErrorPayload(error)) return new TranslationError(error.code, error.message)
  if (error instanceof Error) return new TranslationError('translation-failed', error.message)
  if (typeof error === 'string') {
    try {
      const parsed: unknown = JSON.parse(error)
      if (isTranslationErrorPayload(parsed)) return new TranslationError(parsed.code, parsed.message)
    } catch {
      // Older native builds reject with a plain diagnostic string.
    }
    return new TranslationError('translation-failed', error)
  }
  return new TranslationError('translation-failed', String(error))
}

// Validate the two fields the UI consumes from an untyped IPC rejection.
function isTranslationErrorPayload(value: unknown): value is { code: string; message: string } {
  if (!value || typeof value !== 'object') return false
  const payload = value as Record<string, unknown>
  return typeof payload.code === 'string' && typeof payload.message === 'string'
}
