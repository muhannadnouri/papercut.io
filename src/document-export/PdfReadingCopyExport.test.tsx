// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { act } from 'react'
import {
  createRoot,
  type Root,
} from 'react-dom/client'
import {
  afterEach,
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { uploadedPdfHasOcrText } from '../uploads/DocumentUploads'
import type { UploadedDocumentTextStatus } from '../uploads/DocumentUploads'
import { PdfReadingCopyExport } from './PdfReadingCopyExport'
import { usePdfReadingCopyAvailability } from './usePdfReadingCopyAvailability'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('../uploads/DocumentUploads', () => ({ uploadedPdfHasOcrText: vi.fn() }))
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }))

const documentUrl = '/uploads/test.pdf'
let container: HTMLDivElement
let root: Root
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.resetAllMocks()
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

function Reader({ status, busy = false }: {
  status: UploadedDocumentTextStatus
  busy?: boolean
}) {
  const available = usePdfReadingCopyAvailability(documentUrl, status, busy)
  return available ? <PdfReadingCopyExport documentUrl={documentUrl} /> : null
}

it('offers export when a previously recognized PDF is reopened', async () => {
  vi.mocked(uploadedPdfHasOcrText).mockResolvedValue(true)
  await act(async () => root.render(<Reader status="recognition-required" />))
  expect(container.querySelector('button')).toBeNull()
  await act(async () => root.render(<Reader status="ready" />))
  expect(vi.mocked(uploadedPdfHasOcrText)).toHaveBeenCalledWith(documentUrl)
  expect(container.querySelector('button')?.textContent).toContain('reader.pdf.exportReadingCopy')
  await act(async () => root.render(<Reader status="ready" busy />))
  expect(container.querySelector('button')).toBeNull()
})

it('keeps cancellation quiet and retryable and announces the completed export', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(false).mockRejectedValueOnce('disk error').mockResolvedValueOnce(true)
  await act(async () => root.render(<PdfReadingCopyExport documentUrl={documentUrl} />))
  const click = () => act(async () => container.querySelector('button')!.click())
  await click()
  expect(container.querySelector('[role="status"], [role="alert"]')).toBeNull()
  await click()
  expect(container.querySelector('[role="alert"]')?.textContent).toContain('reader.pdf.readingCopyExportFailed')
  await click()
  expect(invoke).toHaveBeenLastCalledWith('export_pdf_reading_copy', { documentUrl })
  expect(container.querySelector('[role="status"]')?.textContent).toContain('reader.pdf.readingCopyExported')
})
