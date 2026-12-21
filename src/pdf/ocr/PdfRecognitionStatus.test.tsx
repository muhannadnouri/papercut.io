// @vitest-environment jsdom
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
    expect(resume).toHaveBeenCalledWith(documentUrl, 'ara', undefined, 'myna')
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
