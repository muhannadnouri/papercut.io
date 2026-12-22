// @vitest-environment jsdom
import type { PdfRecognitionIssues } from './recognizePdf'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import i18n, { changeAppLocale } from '../../i18n'
import { PDF_OCR_INTERRUPTED } from './pdfRecognitionJob'
import { PdfRecognitionStatus } from './PdfRecognitionStatus'

it.each(['en', 'ar'])('resumes interrupted OCR or explicitly confirms discard (%s)', async locale => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  await changeAppLocale(locale)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const resume = vi.fn()
  const discard = vi.fn()
  const documentUrl = '/uploads/abcdef.pdf'
  try {
    await act(() => root.render(<PdfRecognitionStatus
      t={i18n.t} onCancel={vi.fn()} onRecognize={resume} onDiscard={discard} showDocumentTitle
      status={{
        status: 'error',
        format: 'pdf-ocr',
        message: PDF_OCR_INTERRUPTED,
        recognitionLanguage: 'ara',
        recognitionEngine: 'myna',
        title: 'كتاب ABC',
        documentUrl,
      }} />))
    expect(document.documentElement.dir).toBe(locale === 'ar' ? 'rtl' : 'ltr')
    expect(host.querySelector('bdi')?.textContent).toBe('كتاب ABC')
    const [resumeButton, discardButton] = host.querySelectorAll('button')
    expect(resumeButton.textContent).toBe(locale === 'ar' ? 'استئناف التعرّف على النص' : 'Resume Recognition')
    await act(() => resumeButton.click())
    expect(resume).toHaveBeenCalledWith(documentUrl, 'ara', undefined, 'myna', 'resume')
    await act(() => discardButton.click())
    await act(() => document.querySelector<HTMLButtonElement>('.app-dialog-cancel')!.click())
    expect(discard).not.toHaveBeenCalled()
    await act(() => discardButton.click())
    await act(() => document.querySelector<HTMLButtonElement>('.app-dialog-danger')!.click())
    expect(discard).toHaveBeenCalledOnce()
  } finally {
    await act(() => root.unmount())
    host.remove()
    await changeAppLocale('en')
    vi.unstubAllGlobals()
  }
})

it.each(['en', 'ar'])('keeps Library review compact and retries only the flagged pages (%s)', async locale => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  await changeAppLocale(locale)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const retry = vi.fn()
  const documentUrl = '/uploads/book.pdf'
  const single = {
    failedPages: [],
    lowConfidencePages: [17],
    unrecognizedPages: [],
  }
  const render = (recognitionIssues: PdfRecognitionIssues, url?: string) =>
    act(() => root.render(<PdfRecognitionStatus t={i18n.t} showDocumentTitle onCancel={vi.fn()} onRecognize={retry}
      status={{
        status: 'recognized',
        title: 'كتاب ABC',
        format: 'pdf-ocr',
        documentUrl: url,
        recognitionLanguage: 'ara',
        recognitionIssues,
      }} />))
  try {
    await render(single, documentUrl)
    expect(host.querySelector('.pdf-review-open')?.textContent).toBe(i18n.t('reader.pdf.reviewSingle', { page: 17 }))
    expect(host.querySelector('bdi')?.textContent).toBe('كتاب ABC')
    const mixed = {
      failedPages: [2],
      unrecognizedPages: [1],
      lowConfidencePages: Array.from({ length: 2000 }, (_, i) => i + 3),
    }
    await render(mixed, documentUrl)
    expect(host.querySelectorAll('li')).toHaveLength(3)
    expect(host.querySelectorAll('button')).toHaveLength(2)
    expect(host.querySelector('.pdf-review-open.pdf-recognition-action-primary')).toBeTruthy()
    await act(() => host.querySelector<HTMLButtonElement>('.pdf-recognition-again')!.click())
    expect(document.querySelector('.app-dialog')?.textContent).toContain(i18n.t('reader.pdf.retryScope', { count: 2002 }))
    await act(() => document.querySelector<HTMLButtonElement>('.app-dialog-submit')!.click())
    expect(retry).toHaveBeenCalledWith(documentUrl, 'ara', mixed, 'tesseract')
    await render({
      ...single,
      failedPages: [9],
      lowConfidencePages: [],
    }, documentUrl)
    expect(host.querySelectorAll('li')).toHaveLength(1)
    expect(host.querySelector('.pdf-recognition-again.pdf-recognition-action-primary')).toBeTruthy()
    await render(mixed)
    expect(host.querySelector('button')).toBeNull()
    expect(host.textContent).toContain(i18n.t('reader.pdf.reviewUnavailable'))
  } finally {
    await act(() => root.unmount())
    host.remove()
    await changeAppLocale('en')
    vi.unstubAllGlobals()
  }
})

it.each(['en', 'ar'])('shows activity for a single retry and completed work for sparse targets (%s)', async locale => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  await changeAppLocale(locale)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const render = (completed: number, targets: number, pageCount = 380) =>
    act(() => root.render(<PdfRecognitionStatus t={i18n.t} onCancel={vi.fn()} onRecognize={vi.fn()}
      status={{
        status: 'recognizing',
        format: 'pdf-ocr',
        recognitionProgress: {
          phase: 'recognizing',
          pageNumber: pageCount,
          pageCount,
          completed,
          targets,
        },
      }} />))
  try {
    for (const count of [1, 380]) {
      await render(0, 1, count)
      expect(host.querySelector('.spinner')).toBeTruthy()
      expect(host.querySelector('[role="progressbar"]')).toBeNull()
    }
    await render(1, 2)
    expect(host.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('50')
    expect(host.textContent).toContain(i18n.t('reader.pdf.recognizingPage', {
      current: 380,
      total: 380,
    }))
    await render(1999, 2000, 2000)
    expect(host.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')).toBe('99')
  } finally {
    await act(() => root.unmount())
    host.remove()
    await changeAppLocale('en')
    vi.unstubAllGlobals()
  }
})
