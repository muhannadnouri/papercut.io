// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { changeAppLocale } from '../../i18n'
import type { DocumentImportStatus } from '../../hooks/libraryOperationStatus'
import { LibraryOperationStatus } from './LibraryOperationStatus'

it.each(['en', 'ar'])('protects camera scans and links deferred OCR to recovery (%s)', async locale => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  await changeAppLocale(locale)
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const cancel = vi.fn()
  const review = vi.fn()
  const render = (status: DocumentImportStatus) => act(() => root.render(
    <LibraryOperationStatus status={status} documents={[]} busy={false} onDiscard={vi.fn()}
      onRecognizeDocument={vi.fn()} onCancelBatch={cancel} onReviewPending={review} />,
  ))
  const click = (selector: string) => act(() => document.querySelector<HTMLButtonElement>(selector)!.click())
  try {
    await render({
      status: 'importing',
      format: 'scan',
    })
    expect(document.documentElement.dir).toBe(locale === 'ar' ? 'rtl' : 'ltr')
    await click('.job-cancel-button')
    expect(document.querySelector('.app-dialog-danger')?.textContent).toBe(locale === 'ar' ? 'إيقاف الاستيراد' : 'Stop Importing')
    await click('.app-dialog-cancel')
    expect(cancel).not.toHaveBeenCalled()
    await click('.job-cancel-button')
    await click('.app-dialog-danger')
    expect(cancel).toHaveBeenCalledOnce()
    await click('.job-cancel-button')
    await render({
      status: 'recognizing',
      format: 'pdf-ocr',
      documentUrl: '/uploads/aa.pdf',
    })
    expect(document.querySelector('.app-dialog-danger')).toBeNull()
    await click('.job-cancel-button')
    expect(cancel).toHaveBeenCalledTimes(2)
    for (const format of ['batch', 'drop', 'open', 'folder', 'photos'] as const) {
      cancel.mockClear()
      await render({
        status: 'importing',
        format,
      })
      await click('.job-cancel-button')
      expect(cancel).toHaveBeenCalledOnce()
    }
    await render({
      status: 'imported',
      format: 'scan',
      recognitionDeferred: true,
      batchResult: {
        selected: 1,
        processed: 1,
        imported: [{
          id: 'aa',
          url: '/uploads/aa.pdf',
          title: 'كتاب',
          format: 'pdf',
          sourceKind: 'pdf',
          sections: 1,
          importedAtMs: 1,
          bytes: 100,
          textStatus: 'recognition-required',
        }],
        alreadyInLibrary: [],
        failures: [],
        cancelled: false,
      },
    })
    expect(host.querySelector('strong')?.textContent).toBe(locale === 'ar'
      ? 'حُفظ المستند الممسوح ضوئيًا في مكتبتك.' : 'Scan saved to your Library.')
    expect(host.querySelector('button')?.textContent).toBe(locale === 'ar' ? 'مراجعة المهمة السابقة' : 'Review Pending Recognition')
    await click('.pdf-recognition-action-primary')
    expect(review).toHaveBeenCalledOnce()
  } finally {
    await act(() => root.unmount())
    host.remove()
    vi.unstubAllGlobals()
  }
})
