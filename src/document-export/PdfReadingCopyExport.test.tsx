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
import {
  readPdfNavigation,
  readPdfPageImages,
} from './pdfNavigation'
import { usePdfReadingCopyAvailability } from './usePdfReadingCopyAvailability'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('./pdfNavigation', () => ({
  readPdfNavigation: vi.fn(),
  readPdfPageImages: vi.fn(),
}))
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
  return available ? <PdfReadingCopyExport documentUrl={documentUrl} onNotice={() => {}} /> : null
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

it('sends save outcomes to the app and keeps picker cancellation quiet', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(false).mockRejectedValueOnce('disk error').mockResolvedValueOnce(true)
  const onNotice = vi.fn()
  await act(async () => root.render(<PdfReadingCopyExport documentUrl={documentUrl} onNotice={onNotice} />))
  const click = () => act(async () => container.querySelector('button')!.click())
  await click()
  expect(onNotice).not.toHaveBeenCalled()
  await click()
  expect(onNotice).toHaveBeenLastCalledWith({
    status: 'error',
    message: 'reader.pdf.readingCopyExportFailed',
  })
  await click()
  expect(invoke).toHaveBeenLastCalledWith('export_pdf_reading_copy', {
    documentUrl,
    options: {
      continuous: false,
      showSourcePageLinks: false,
    },
  })
  expect(onNotice).toHaveBeenLastCalledWith({
    status: 'success',
    message: 'reader.pdf.readingCopyExported',
  })
  expect(container.querySelector('[role="status"], [role="alert"]')).toBeNull()
})

it('exports a continuous reading copy without repeated source links', async () => {
  vi.mocked(invoke).mockResolvedValue(true)
  await act(async () => root.render(<PdfReadingCopyExport documentUrl={documentUrl} onNotice={() => {}} />))
  expect(container.querySelector('details')?.open).toBeFalsy()
  await act(async () => {
    const radios = container.querySelectorAll<HTMLInputElement>('input[type="radio"]')
    radios[1].click()
  })
  await act(async () => container.querySelector('button')!.click())
  expect(invoke).toHaveBeenLastCalledWith('export_pdf_reading_copy', {
    documentUrl,
    options: {
      continuous: true,
      showSourcePageLinks: false,
    },
  })
})

it('passes native PDF navigation to the export writer when available', async () => {
  const navigation = {
    labels: ['i', '1'],
    outline: [],
    notes: [],
  }
  vi.mocked(readPdfNavigation).mockResolvedValue(navigation)
  vi.mocked(invoke).mockResolvedValue(true)
  await act(async () => root.render(<PdfReadingCopyExport documentUrl={documentUrl} onNotice={() => {}} />))
  await act(async () => container.querySelector('button')!.click())
  expect(readPdfNavigation).toHaveBeenCalledWith(documentUrl)
  expect(invoke).toHaveBeenCalledWith('export_pdf_reading_copy', {
    documentUrl,
    options: {
      continuous: false,
      showSourcePageLinks: false,
      navigation,
    },
  })
})

it('validates selected PDF pages and includes only the requested skipped-page images', async () => {
  vi.mocked(invoke).mockResolvedValue(true)
  vi.mocked(readPdfPageImages).mockResolvedValue({ 2: 'jpeg' })
  await act(async () => root.render(<PdfReadingCopyExport documentUrl={documentUrl} pageCount={3} onNotice={() => {}} />))
  await act(async () => {
    container.querySelectorAll<HTMLInputElement>('input[type="radio"]')[3].click()
  })
  const button = container.querySelector<HTMLButtonElement>('button')!
  expect(button.disabled).toBe(true)
  const input = container.querySelector<HTMLInputElement>('input[type="text"]')!
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
  await act(async () => {
    setter.call(input, '1, 3')
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  expect(button.disabled).toBe(false)
  await act(async () => button.click())
  expect(readPdfPageImages).toHaveBeenCalledWith(documentUrl, 3, [1, 3])
  expect(invoke).toHaveBeenCalledWith('export_pdf_reading_copy', {
    documentUrl,
    options: {
      continuous: false,
      showSourcePageLinks: false,
      selectedPages: [1, 3],
      skippedImages: { 2: 'jpeg' },
    },
  })
})
