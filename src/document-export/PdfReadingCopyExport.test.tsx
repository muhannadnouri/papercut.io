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
import { PdfReadingCopyExport } from './PdfReadingCopyExport'
import {
  readPdfNavigation,
  readPdfPageImages,
} from './pdfNavigation'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('./pdfNavigation', () => ({
  readPdfNavigation: vi.fn(),
  readPdfPageImages: vi.fn(),
}))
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

it('sends save outcomes to the app and keeps picker cancellation quiet', async () => {
  vi.mocked(readPdfNavigation).mockImplementation(async (_url, _selected, signal) => {
    // Early iOS 15 provides the aborted flag but no throwIfAborted method.
    Object.defineProperty(signal, 'throwIfAborted', { value: undefined })
    return undefined
  })
  vi.mocked(invoke).mockResolvedValueOnce(null).mockRejectedValueOnce('disk error').mockResolvedValueOnce({ exceedsImportLimit: false })
  const onNotice = vi.fn()
  await act(async () => root.render(<PdfReadingCopyExport onCancel={() => {}} documentUrl={documentUrl} onNotice={onNotice} />))
  const click = () => act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
  await click()
  expect(onNotice).not.toHaveBeenCalled()
  await click()
  expect(onNotice).not.toHaveBeenCalled()
  expect(container.querySelector('[role="alert"]')?.textContent).toBe('reader.pdf.readingCopyExportFailed')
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
  await act(async () => root.render(<PdfReadingCopyExport onCancel={() => {}} documentUrl={documentUrl} onNotice={() => {}} />))
  await act(async () => {
    const radios = container.querySelectorAll<HTMLInputElement>('input[type="radio"]')
    radios[1].click()
  })
  await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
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
  await act(async () => root.render(<PdfReadingCopyExport onCancel={() => {}} documentUrl={documentUrl} onNotice={() => {}} />))
  await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
  expect(readPdfNavigation).toHaveBeenCalledWith(documentUrl, undefined, expect.any(AbortSignal))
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
  vi.mocked(invoke).mockResolvedValueOnce('stage-id')
  vi.mocked(readPdfPageImages).mockImplementationOnce(async (_, _count, _pages, _signal, stage) => stage(2, 'jpeg'))
  await act(async () => root.render(<PdfReadingCopyExport onCancel={() => {}} documentUrl={documentUrl} pageCount={3} onNotice={() => {}} />))
  await act(async () => {
    container.querySelectorAll<HTMLInputElement>('input[type="radio"]')[1].click()
  })
  const button = container.querySelector<HTMLButtonElement>('.app-dialog-submit')!
  expect(button.disabled).toBe(true)
  const input = container.querySelector<HTMLInputElement>('input[type="text"]')!
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
  const editRange = (value: string) => act(async () => {
    setter.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  const hint = document.getElementById(input.getAttribute('aria-describedby')!)!
  expect(hint.textContent).toBe('reader.pdf.readingCopyRangeHint')
  const feedback = container.querySelector('[role="status"]')!
  expect(feedback.textContent).toBe('reader.pdf.readingCopyRangeHint')
  await editRange('999')
  expect(input.getAttribute('aria-invalid')).toBe('true')
  expect(feedback.textContent).toBe('reader.pdf.readingCopyInvalidRange')
  expect(hint.textContent).toBe('reader.pdf.readingCopyRangeHint')
  expect(container.textContent).not.toContain('reader.pdf.readingCopyUnselectedPages')
  expect(button.disabled).toBe(true)
  await editRange('1, 3')
  expect(input.hasAttribute('aria-invalid')).toBe(false)
  expect(feedback.textContent).toBe('reader.pdf.readingCopySummaryImages')
  const unselected = [...container.querySelectorAll('fieldset')].find(group =>
    group.querySelector('legend')?.textContent === 'reader.pdf.readingCopyUnselectedPages')!
  await act(async () => unselected.querySelectorAll<HTMLInputElement>('input')[1].click())
  expect(feedback.textContent).toBe('reader.pdf.readingCopySummaryOmitted')
  await act(async () => unselected.querySelectorAll<HTMLInputElement>('input')[0].click())
  expect(button.disabled).toBe(false)
  await act(async () => button.click())
  expect(readPdfPageImages).toHaveBeenCalledWith(documentUrl, 3, [1, 3], expect.any(AbortSignal), expect.any(Function))
  expect(readPdfNavigation).toHaveBeenCalledWith(documentUrl, [1, 3], expect.any(AbortSignal))
  expect(invoke).toHaveBeenCalledWith('export_pdf_reading_copy', {
    documentUrl,
    options: {
      continuous: false,
      showSourcePageLinks: false,
      selectedPages: [1, 3],
      imageStage: 'stage-id',
    },
  })
  vi.mocked(invoke).mockClear().mockResolvedValueOnce('cancelled-stage')
  vi.mocked(readPdfPageImages).mockImplementationOnce(async (_, _count, _pages, _signal, stage) => {
    await stage(2, 'jpeg')
    container.querySelector<HTMLButtonElement>('.app-dialog-cancel')!.click()
  })
  await act(async () => button.click())
  expect(invoke).toHaveBeenCalledTimes(2)
  expect(invoke).toHaveBeenLastCalledWith('discard_pdf_page_images', { stage: 'cancelled-stage' })
})

it('explains export limits and warns about browser-only files after saving', async () => {
  const onNotice = vi.fn()
  vi.mocked(invoke).mockRejectedValueOnce('PDF reading layout exceeds the export limit.')
    .mockResolvedValueOnce({ exceedsImportLimit: true })
  await act(async () => root.render(<PdfReadingCopyExport onCancel={() => {}} documentUrl={documentUrl} onNotice={onNotice} />))
  const click = () => act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
  await click()
  expect(onNotice).not.toHaveBeenCalled()
  expect(container.querySelector('[role="alert"]')?.textContent).toBe('reader.pdf.exportTooLarge')
  await click()
  expect(onNotice).toHaveBeenLastCalledWith({
    status: 'success',
    message: 'reader.pdf.exportBrowserOnly',
  })
})

it('cancels preparation without opening the native picker or closing the options', async () => {
  const onCancel = vi.fn()
  vi.mocked(readPdfNavigation).mockImplementationOnce(async (_, __, signal) => {
    await new Promise(resolve => signal?.addEventListener('abort', resolve))
    return undefined
  })
  await act(async () => root.render(<PdfReadingCopyExport onCancel={onCancel} documentUrl={documentUrl} onNotice={() => {}} />))
  await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
  await act(async () => container.querySelector<HTMLButtonElement>('.app-dialog-cancel')!.click())
  expect(invoke).not.toHaveBeenCalled()
  expect(onCancel).not.toHaveBeenCalled()
  expect(container.querySelector<HTMLButtonElement>('.app-dialog-submit')!.disabled).toBe(false)
})
