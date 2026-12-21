// @vitest-environment jsdom
import {
  expect,
  it,
  vi,
} from 'vitest'
import { readPdfNavigation } from './pdfNavigation'

const { getDocument } = vi.hoisted(() => ({ getDocument: vi.fn() }))
vi.mock('../pdf/pdfJs', () => ({
  loadPdfJs: async () => ({
    getDocument,
    AnnotationType: { LINK: 2 },
  }),
  pdfJsAssetRoot: () => 'http://localhost/pdfjs/',
}))
vi.mock('../uploads/DocumentUploads', () => ({
  getUploadedPdfAssetUrl: async () => 'http://localhost/source.pdf',
}))

it('uses native page labels, meaningful bookmarks, and reciprocal numeric note links', async () => {
  const destroy = vi.fn()
  const cleanup = vi.fn()
  const pdf = {
    numPages: 3,
    getPageLabels: async () => ['i', '1', '2'],
    getOutline: async () => [{
      title: 'Chapter',
      dest: [1, { name: 'Fit' }],
      items: [{
        title: 'Section',
        dest: [2, { name: 'Fit' }],
        items: [],
      }],
    }],
    getAnnotationsByType: async () => [
      {
        pageIndex: 1,
        rect: [10, 90, 14, 100],
        dest: 'note',
      },
      {
        pageIndex: 2,
        rect: [10, 10, 14, 20],
        dest: [1, { name: 'XYZ' }, 10, 90],
      },
      {
        pageIndex: 0,
        rect: [10, 90, 14, 100],
        dest: [2, { name: 'XYZ' }, 10, 10],
      },
    ],
    getDestination: async () => [2, { name: 'XYZ' }, 10, 10],
    getPage: async (page: number) => ({
      cleanup,
      getTextContent: async () => ({
        items: [{
          str: page === 1 ? '9' : page === 3 ? '٧' : '7',
          transform: [1, 0, 0, 1, 10, page === 3 ? 10 : 90],
          width: 4,
          height: 8,
        }],
      }),
    }),
  }
  getDocument.mockReturnValueOnce({
    promise: Promise.resolve(pdf),
    destroy,
  })
  const controller = new AbortController()
  Object.defineProperty(controller.signal, 'throwIfAborted', { value: undefined })
  expect(await readPdfNavigation('/uploads/example.pdf', undefined, controller.signal)).toEqual({
    labels: ['i', '1', '2'],
    outline: [
      {
        title: 'Chapter',
        page: 2,
        depth: 0,
      },
      {
        title: 'Section',
        page: 3,
        depth: 1,
      },
    ],
    notes: [{
      page: 2,
      number: 7,
      targetPage: 3,
    }],
  })
  expect(cleanup).toHaveBeenCalledTimes(3)
  expect(destroy).toHaveBeenCalledOnce()
  cleanup.mockClear()
  getDocument.mockReturnValueOnce({
    promise: Promise.resolve(pdf),
    destroy,
  })
  const subset = await readPdfNavigation('/uploads/example.pdf', [2])
  expect(subset?.notes).toEqual([])
  expect(cleanup).not.toHaveBeenCalled()
})

it('discards automatic flat per-page bookmarks and tolerates missing metadata', async () => {
  const destroy = vi.fn()
  getDocument.mockReturnValueOnce({
    promise: Promise.resolve({
      numPages: 2,
      getPageLabels: async () => null,
      getOutline: async () => [1, 0].map(index => ({
        title: String(index),
        dest: [index, { name: 'Fit' }],
        items: [],
      })),
      getAnnotationsByType: async () => {
        throw new Error('unavailable')
      },
    }),
    destroy,
  })
  expect(await readPdfNavigation('/uploads/example.pdf')).toBeUndefined()
  expect(destroy).toHaveBeenCalledOnce()
})
