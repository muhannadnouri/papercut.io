import {
  beforeEach,
  expect,
  it,
  vi,
} from 'vitest'
import { indexImportedPdfs } from '../pdfImport'
import {
  isPdfOcrPageImprovement,
  recognizePdfDocument,
} from './recognizePdf'
import {
  beginUploadedPdfRecognition,
  discardUploadedPdfRecognition,
  finalizeUploadedPdf,
  getUploadedPdfPageText,
  storeUploadedPdfPageText,
  type PdfPageTextLayer,
} from '../../uploads/DocumentUploads'

const getPage = vi.hoisted(() => vi.fn(async () => ({
  getTextContent: async () => ({ items: [] }),
  getOperatorList: async () => ({
    fnArray: [1],
    argsArray: [[]],
  }),
  getViewport: () => ({
    width: 100,
    height: 100,
  }),
  cleanup: vi.fn(),
})))
vi.mock('../pdfJs', () => ({
  pdfJsAssetRoot: () => '',
  loadPdfJs: async () => ({
    OPS: { paintImageXObject: 1 },
    Util: { transform: () => [1, 0, 0, 1, 0, 0] },
    getDocument: () => ({
      promise: Promise.resolve({
        numPages: 3,
        getMetadata: async () => null,
        getPage,
      }),
      destroy: async () => {},
    }),
  }),
}))
vi.mock('../../uploads/DocumentUploads', () => ({
  getUploadedPdfSource: async () => new Uint8Array(),
  getUploadedPdfAssetUrl: async () => 'fixture.pdf',
  beginUploadedPdfRecognition: vi.fn(),
  discardUploadedPdfRecognition: vi.fn(async () => {}),
  getUploadedPdfPageText: vi.fn(async (_url: string, index: number, attempt?: string) => attempt ? null : ({
    blocks: index === 1 ? [] : [{
      text: 'Existing text',
      confidence: 1,
    }],
  })),
  storeUploadedPdfPageText: vi.fn(),
  finalizeUploadedPdf: vi.fn(),
}))

const document = {
  id: 'aa',
  url: '/uploads/aa.pdf',
  title: 'Example',
  format: 'pdf',
  sourceKind: 'pdf',
  textStatus: 'ready',
  sections: 3,
  bytes: 1,
  importedAtMs: 0,
} as const

beforeEach(() => vi.clearAllMocks())

it('keeps resumed pages on a read failure but discards them on explicit cancellation', async () => {
  const onInterrupted = vi.fn(() => true)
  const options = {
    engine: engine(),
    attempt: 'saved',
    onInterrupted,
  }
  vi.mocked(getUploadedPdfPageText).mockRejectedValueOnce(new Error('locked'))
  await expect(recognizePdfDocument(document, 'ara', options)).rejects.toThrow('locked')
  expect(onInterrupted).toHaveBeenCalledWith('saved')
  expect(discardUploadedPdfRecognition).not.toHaveBeenCalled()

  const controller = new AbortController()
  await expect(recognizePdfDocument(document, 'ara', {
    ...options,
    signal: controller.signal,
    onStarted: () => controller.abort(),
  })).rejects.toMatchObject({ name: 'AbortError' })
  expect(onInterrupted).toHaveBeenCalledOnce()
  expect(discardUploadedPdfRecognition).toHaveBeenCalledWith(document.url, 'saved')
})

it('leaves recovery untouched until native storage has opened', async () => {
  const onStarted = vi.fn()
  vi.mocked(beginUploadedPdfRecognition).mockRejectedValueOnce(new Error('locked'))
  await expect(recognizePdfDocument(document, 'ara', {
    engine: engine(),
    onStarted,
  })).rejects.toThrow('locked')
  expect(onStarted).not.toHaveBeenCalled()
  await recognizePdfDocument(document, 'ara', {
    engine: engine(),
    onStarted,
  })
  expect(onStarted).toHaveBeenCalledOnce()
})

it.each([
  [[3], [[3, 0, 1]]],
  [[1, 3], [[1, 0, 2], [3, 1, 2]]],
  [[], [[1, 0, 3], [2, 1, 3], [3, 2, 3]]],
] as const)('counts finished targets separately from PDF page numbers for %j', async (pages, expected) => {
  const progress: number[][] = []
  await recognizePdfDocument(document, 'eng', {
    engine: engine(),
    improveIssues: pages.length ? {
      failedPages: [...pages],
      lowConfidencePages: [],
      unrecognizedPages: [],
    } : undefined,
    onProgress: event => {
      if (event.phase === 'recognizing') {
        progress.push([event.pageNumber, event.completed!, event.targets!])
      }
    },
  })
  expect(progress).toEqual(expected)
})

it('retries only affected pages and commits usable text with review metadata', async () => {
  const issues = {
    failedPages: [],
    lowConfidencePages: [2],
    unrecognizedPages: [],
  }
  await recognizePdfDocument(document, 'ara', {
    attempt: 'retry',
    improveIssues: issues,
    engine: {
      id: 'tesseract',
      close: async () => {},
      recognize: async () => ({
        schemaVersion: 1,
        pageIndex: 1,
        width: 100,
        height: 100,
        blocks: [{
          text: 'Uncertain',
          confidence: 0.1,
          bounds: [0, 0, 10, 10],
          order: 0,
        }],
      }),
    },
  })
  expect(getPage.mock.calls).toEqual([[2]])
  expect(finalizeUploadedPdf).toHaveBeenCalledWith('/uploads/aa.pdf', 'Example', 3, undefined,
    'ready', 'retry', {
      ...issues,
      engine: 'tesseract',
      language: 'ara',
    }, [1])
})

function layer(text: string, pageIndex: number): PdfPageTextLayer {
  return {
    schemaVersion: 1,
    pageIndex,
    width: 100,
    height: 100,
    blocks: [{
      text,
      confidence: 0.9,
      bounds: [0, 0, 10, 10],
      order: 0,
    }],
  }
}

function engine(text = 'Recognized text') {
  return {
    id: 'tesseract' as const,
    close: vi.fn(async () => {}),
    recognize: vi.fn(async (_page: unknown, index: number) => layer(text, index)),
  }
}

it('runs a requested language change on committed pages and skips only matching staged work', async () => {
  const worker = engine('نص')
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(layer('English', 0)).mockResolvedValueOnce(layer('نص', 0))
  await recognizePdfDocument(document, 'ara', {
    engine: worker,
    attempt: 'arabic',
  })
  expect(worker.recognize.mock.calls.map(call => call[1])).toEqual([1, 2])
  expect(storeUploadedPdfPageText).toHaveBeenCalledWith(document.url, layer('نص', 2), 'arabic')
})

it.each([
  ['A complete paragraph', false],
  ['A', true],
] as const)('protects Myna text and layout during a Tesseract retry (%s)', async (text, structured) => {
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce({
    ...layer(text, 0),
    structure: structured ? { table: 1 } : undefined,
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
    },
  })
  const result = await recognizePdfDocument(document, 'ara', { engine: engine('نص') })
  expect(result.issues.lowConfidencePages).toEqual([1])
  expect(vi.mocked(storeUploadedPdfPageText).mock.calls.map(call => call[1].pageIndex)).toEqual([1, 2])
})

it('keeps the remaining pages after PDF extraction fails and propagates storage failures', async () => {
  const page = await getPage()
  getPage.mockResolvedValueOnce({
    ...page,
    getOperatorList: async () => {
      throw new Error('invalid content')
    },
  })
  const result = await recognizePdfDocument(document, 'eng', { engine: engine() })
  expect(result.issues.failedPages).toEqual([1])
  expect(storeUploadedPdfPageText).toHaveBeenCalledTimes(2)
  vi.mocked(storeUploadedPdfPageText).mockRejectedValueOnce(new Error('disk full'))
  await expect(recognizePdfDocument(document, 'eng', { engine: engine() })).rejects.toThrow('disk full')
  expect(finalizeUploadedPdf).toHaveBeenCalledTimes(1)
})

it.each([true, false])('retains artwork or stronger text on weak retries (art %s)', async art => {
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce({
    ...layer('A', 0),
    blocks: art ? [] : layer('A', 0).blocks,
    structure: art ? { pagePreview: 1 } : undefined,
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
    },
  })
  const worker = engine()
  const result = layer('longer', 0)
  result.blocks[0].confidence = art ? 0.9 : 0.01
  worker.recognize.mockResolvedValueOnce(result)
  await recognizePdfDocument(document, 'eng', { engine: worker })
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([1, 2])
})

it('protects uncropped artwork on text pages during retries', () => {
  const existing = {
    ...layer('A', 0),
    structure: { pagePreview: 1 },
  }
  const candidate = layer('A longer paragraph', 0)
  candidate.ocr = {
    engine: 'myna',
    modelRevision: 'test',
    textRotation: 0,
    readingLayout: [{
      kind: 'pagePreview',
      value: { art: false },
    }],
  }
  expect(isPdfOcrPageImprovement(existing, candidate)).toBe(false)
  candidate.ocr.readingLayout = [{
    kind: 'pagePreview',
    value: { uncovered: true },
  }]
  expect(isPdfOcrPageImprovement(existing, candidate)).toBe(true)
})

it('indexes the rest of a PDF after one unreadable page', async () => {
  getPage.mockRejectedValueOnce(new Error('unreadable page'))
  const onProgress = vi.fn()
  await indexImportedPdfs({
    selected: 2,
    processed: 2,
    imported: [document, {
      ...document,
      sections: 0,
    }],
    alreadyInLibrary: ['Existing.pdf'],
    failures: [],
    cancelled: false,
  }, { onProgress })
  expect(onProgress.mock.calls.map(([event]) => [event.processed, event.pdf.current, event.pdf.total, event.pdf.page])).toEqual([
    [2, 1, 1, undefined],
    [2, 1, 1, 1],
    [2, 1, 1, 2],
    [2, 1, 1, 3],
  ])
  expect(storeUploadedPdfPageText).toHaveBeenCalledTimes(3)
  expect(finalizeUploadedPdf).toHaveBeenCalledOnce()
})

async function mockHybridPage() {
  const page = await getPage()
  getPage.mockResolvedValueOnce({
    ...page,
    getTextContent: async () => ({
      items: [{
        str: 'A long paragraph with enough native text for recognition',
        transform: [],
        width: 10,
      }],
    }),
  } as unknown as typeof page)
}

it('stores recovered native text before publishing a previously empty page', async () => {
  await mockHybridPage()
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce({
    ...layer('', 0),
    blocks: [],
  })
  const worker = engine()
  await recognizePdfDocument(document, 'eng', { engine: worker })
  const recovered = vi.mocked(storeUploadedPdfPageText).mock.calls[0][1]
  expect(recovered.pageIndex).toBe(0)
  expect(recovered.blocks[0].text).toContain('native text')
  expect(recovered.blocks[0].confidence).toBeNull()
  expect(worker.recognize.mock.calls.map(call => call[1])).toEqual([1, 2])
})

it('runs a hybrid page retry and preserves native words', async () => {
  await mockHybridPage()
  const worker = engine()
  const result = await recognizePdfDocument(document, 'eng', {
    engine: worker,
    improveIssues: {
      failedPages: [],
      unrecognizedPages: [],
      lowConfidencePages: [1],
    },
  })
  expect(result.retrySummary).toEqual({
    updated: 0,
    unchanged: 1,
  })
  expect(worker.recognize).toHaveBeenCalledOnce()
  expect(storeUploadedPdfPageText).not.toHaveBeenCalled()
})

it('keeps stronger Tesseract text and flags a low-confidence collapse on a full run', async () => {
  const worker = engine()
  const weak = layer('?', 0)
  weak.blocks[0].confidence = 0.04
  worker.recognize.mockResolvedValueOnce(weak)
  const result = await recognizePdfDocument(document, 'eng', { engine: worker })
  expect(result.issues.lowConfidencePages).toEqual([1])
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([1, 2])
})

it('keeps the warning for a page outside a targeted retry', async () => {
  const issues = {
    failedPages: [],
    unrecognizedPages: [],
    lowConfidencePages: [3],
  }
  const result = await recognizePdfDocument({
    ...document,
    ocrReview: {
      ...issues,
      engine: 'myna',
      language: 'eng',
    },
  }, 'eng', {
    engine: engine(),
    improveIssues: {
      ...issues,
      lowConfidencePages: [2],
    },
  })
  expect(result.issues.lowConfidencePages).toEqual([3])
})

it('publishes source previews without marking an image-only PDF searchable', async () => {
  const preview = (pageIndex: number): PdfPageTextLayer => ({
    ...layer('', pageIndex),
    blocks: [],
    ocr: {
      engine: 'myna',
      modelRevision: 'test',
      textRotation: 0,
      readingLayout: [{
        kind: 'pagePreview',
        value: { art: true },
      }],
    },
  })
  for (let index = 0; index < 3; index++) {
    const empty = {
      ...layer('', index),
      blocks: [],
    }
    vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(empty).mockResolvedValueOnce(empty)
  }
  await recognizePdfDocument(document, 'eng', {
    engine: {
      id: 'myna',
      close: async () => {},
      recognize: async (_, index) => preview(index),
    },
  })
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0].slice(4)).toEqual([
    'recognition-required', expect.any(String), expect.objectContaining({ imageOnly: true }), [0, 1, 2],
  ])
})

it.each(['paragraph', 'heading'])('rejects a %s that would lose a figure', async kind => {
  const ocr = {
    engine: 'myna',
    modelRevision: 'test',
    textRotation: 0,
  } as const
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce({
    ...layer('Title', 0),
    ocr,
    structure: { figure: 1 },
  })
  await recognizePdfDocument(document, 'eng', {
    engine: {
      id: 'myna',
      close: async () => {},
      recognize: async (_, index) => ({
        ...layer('Longer paragraph without layout', index),
        ocr: {
          ...ocr,
          readingLayout: [{ kind }],
        },
      }),
    },
  })
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([1, 2])
})

it('preserves a page when only its page number was recognized confidently', async () => {
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(layer('a'.repeat(1000), 0))
  const worker = engine()
  worker.recognize.mockResolvedValueOnce(layer('12', 0))
  const result = await recognizePdfDocument(document, 'eng', { engine: worker })
  expect(result.issues.lowConfidencePages).toEqual([1])
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([1, 2])
})

it('rebuilds a damaged layer but aborts on database failure', async () => {
  vi.mocked(getUploadedPdfPageText).mockRejectedValueOnce('pdf-layer-repair: Invalid page')
  await recognizePdfDocument(document, 'eng', { engine: engine() })
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([0, 1, 2])
  vi.mocked(getUploadedPdfPageText).mockRejectedValueOnce(new Error('database locked'))
  await expect(recognizePdfDocument(document, 'eng', { engine: engine() })).rejects.toThrow('database locked')
  expect(finalizeUploadedPdf).toHaveBeenCalledOnce()
})

it('repairs an out-of-scope missing layer without inflating retry counts', async () => {
  vi.mocked(getUploadedPdfPageText).mockRejectedValueOnce('pdf-layer-repair: Missing page')
    .mockRejectedValueOnce('No staged recognition for this page')
  const result = await recognizePdfDocument(document, 'eng', {
    engine: engine(),
    improveIssues: {
      failedPages: [2],
      unrecognizedPages: [],
      lowConfidencePages: [],
    },
  })
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([0, 1])
  expect(result.retrySummary).toEqual({
    updated: 1,
    unchanged: 0,
  })
})

it('accepts a shorter Myna correction without sacrificing warnings, layout or coverage', () => {
  const myna = (text: string): PdfPageTextLayer => ({
    ...layer(text, 0),
    ocr: {
      engine: 'myna',
      modelRevision: 'model',
      textRotation: 0,
    },
  })
  const body = 'This passage about the city has enough words to verify the correction.'
  const old = myna(body + ' Co}:lumn 42\nنهاية الفصل')
  const improved = myna(body + ' Column 42\nنهاية الفصل')
  expect(isPdfOcrPageImprovement(old, improved)).toBe(true)
  expect(isPdfOcrPageImprovement(improved, old)).toBe(false)
  expect(isPdfOcrPageImprovement(old, myna(body + ' Column 43\nنهاية الفصل'))).toBe(false)
  expect(isPdfOcrPageImprovement(old, myna(body + ' Column 42'))).toBe(false)
  improved.ocr!.needsReview = true
  expect(isPdfOcrPageImprovement(old, improved)).toBe(false)
  old.ocr!.needsReview = true
  old.structure = { figure: 1 }
  expect(isPdfOcrPageImprovement(old, improved)).toBe(false)
  improved.ocr!.readingLayout = [{ kind: 'figure' }]
  expect(isPdfOcrPageImprovement(old, improved)).toBe(true)
})

it('rechecks older staged Myna results and resumes current corrections on targeted retries', async () => {
  const saved = (index: number, layoutVersion: number, text: string): PdfPageTextLayer => ({
    ...layer(text, index),
    ocr: {
      engine: 'myna',
      modelRevision: 'current',
      textRotation: 0,
      layoutVersion,
    },
  })
  const body = 'قراءة النص العربي مع الحفاظ على ترتيب الكلمات والأرقام في هذه الصفحة ١٢٣'
  const damaged = saved(0, 8, body + ' ك}:تاب')
  const fixed = saved(0, 9, body + ' كتاب')
  vi.mocked(getUploadedPdfPageText)
    .mockResolvedValueOnce(damaged).mockResolvedValueOnce(damaged)
    .mockResolvedValueOnce(saved(1, 8, body)).mockResolvedValueOnce(saved(1, 9, body))
  const recognize = vi.fn(async () => fixed)
  const result = await recognizePdfDocument(document, 'ara', {
    engine: {
      id: 'myna',
      modelRevision: 'current',
      layoutVersion: 9,
      close: async () => {},
      recognize,
    },
    attempt: 'resume',
    improveIssues: {
      failedPages: [],
      lowConfidencePages: [1, 2],
      unrecognizedPages: [],
    },
  })
  expect(recognize).toHaveBeenCalledOnce()
  expect(storeUploadedPdfPageText).toHaveBeenCalledWith(document.url, fixed, 'resume')
  expect(vi.mocked(finalizeUploadedPdf).mock.calls[0][7]).toEqual([0, 1])
  expect(result.retrySummary).toEqual({
    updated: 2,
    unchanged: 0,
  })
})

it('upgrades matching visual runs without overwriting prior edits or dropping structure', () => {
  const original = 'ﻡﻼﺳAB-704١٢'
  const previous = layer(original, 0)
  const native = layer('سلام\nAB-704\n١٢', 0)
  const source = { items: [{ str: original }] } as Parameters<typeof isPdfOcrPageImprovement>[3]
  const ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
  } as const
  previous.ocr = ocr
  const next = {
    ...native,
    ocr,
  }
  expect(isPdfOcrPageImprovement(previous, next, native, source)).toBe(true)
  previous.blocks[0].text = 'ﻡﻼﺳAB-794١٢'
  expect(isPdfOcrPageImprovement(previous, next, native, source)).toBe(false)
  previous.blocks[0].text = original
  previous.structure = { figure: 1 }
  expect(isPdfOcrPageImprovement(previous, next, native, source)).toBe(false)
})

it('rejects longer Arabic retries that change codes or quantities', () => {
  const ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
  } as const
  const saved = {
    ...layer('تقرير AB-704\n١٢', 0),
    ocr,
  }
  for (const text of ['تقرير الشحن XY-704\n١٢', 'تقرير الشحن AB-704\n١٣']) {
    expect(isPdfOcrPageImprovement(saved, {
      ...layer(text, 0),
      ocr,
    })).toBe(false)
  }
})

it('keeps a damaged saved Arabic page in review when a full Tesseract pass skips native text', async () => {
  await mockHybridPage()
  const saved = layer('وصلت الشحنة إلى بي\0وت صباح اليوم', 0)
  saved.blocks[0].confidence = null
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(saved)
  const worker = engine()
  const result = await recognizePdfDocument(document, 'ara', { engine: worker })
  expect(result.issues.lowConfidencePages).toContain(1)
  expect(worker.recognize.mock.calls.map(call => call[1])).not.toContain(0)
})

it('requires native evidence for new Arabic table boundaries on retry', () => {
  const values = ['عدن', '١٠٫٥٠', '٢', '٢١٫٠٠']
  const native = layer('', 0)
  native.blocks = values.map((text, order) => ({
    ...layer(text, 0).blocks[0],
    bounds: [order * 20, 0, 10, 10],
    order,
    confidence: null,
  }))
  const source = { items: values.map(str => ({ str })) } as Parameters<typeof isPdfOcrPageImprovement>[3]
  const saved = layer(values.join(' '), 0)
  saved.ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
    readingLayout: [{ kind: 'table' }],
  }
  const candidate = {
    ...native,
    blocks: native.blocks.map(block => ({
      ...block,
      text: block.text + '\n',
    })),
    ocr: saved.ocr,
  }
  expect(isPdfOcrPageImprovement(saved, candidate, native, source)).toBe(true)
  expect(isPdfOcrPageImprovement(saved, candidate, layer(values.join(' '), 0), source)).toBe(false)
  candidate.blocks[1].text = '١٠٫٥٠٢\n'
  candidate.blocks[1].bounds = [20, 0, 30, 10]
  candidate.blocks.splice(2, 1)
  expect(isPdfOcrPageImprovement(saved, candidate, native, source)).toBe(false)
})

it('accepts only verified splits of saved numeric runs when the native footer was painted first', () => {
  const ocr = {
    engine: 'myna',
    textRotation: 0,
    modelRevision: 'r',
    readingLayout: [{ kind: 'table' }],
  } as const
  function grid(values: string[]) {
    const page = layer('', 0)
    page.ocr = {
      ...ocr,
      readingLayout: [...ocr.readingLayout],
    }
    page.blocks = values.map((text, order) => ({
      ...layer(text + '\n', 0).blocks[0],
      bounds: [order * 20, 0, 10, 10],
      order,
    }))
    return page
  }
  const old = grid(['عدن', '١٠٫٥٠٢٫٠٠', 'نهاية'])
  const next = grid(['عدن', '١٠٫٥٠', '٢٫٠٠', 'نهاية'])
  const native = grid(['عدن', '١٠٫٥٠', '٢٫٠٠', 'نهاية'])
  native.blocks.unshift(native.blocks.pop()!)
  const source = { items: native.blocks.map(({ text }) => ({ str: text })) } as Parameters<typeof isPdfOcrPageImprovement>[3]
  expect(isPdfOcrPageImprovement(old, next, native, source)).toBe(true)
  next.blocks[1].bounds[0] += 7
  expect(isPdfOcrPageImprovement(old, next, native, source)).toBe(false)
})

it('recognizes a sideways native page upright and persists displayed selection coordinates', async () => {
  const page = await getPage()
  getPage.mockResolvedValueOnce({
    ...page,
    rotate: 90,
    getViewport: ({ rotation = 90 }: { rotation?: number }) => rotation === 90
      ? {
        width: 300,
        height: 200,
        transform: [0, 1, 1, 0, 0, 0],
      }
      : {
        width: 200,
        height: 300,
        transform: [1, 0, 0, -1, 0, 300],
      },
    getTextContent: async () => ({
      items: [{
        str: 'A long native paragraph followed by a table',
        transform: [10, 0, 0, 10, 20, 40],
        width: 100,
      }],
    }),
  } as unknown as typeof page)
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce({
    ...layer('', 0),
    blocks: [],
  })
  const candidate = layer('A long native paragraph followed by a table', 0)
  candidate.width = 200
  candidate.height = 300
  candidate.blocks[0].bounds = [20, 30, 100, 10]
  candidate.blocks[0].confidence = null
  candidate.ocr = {
    engine: 'myna',
    textRotation: 0,
    modelRevision: 'test',
  }
  const recognize = vi.fn<(...args: unknown[]) => Promise<PdfPageTextLayer>>().mockResolvedValue(candidate)
  await recognizePdfDocument(document, 'eng', {
    engine: {
      id: 'myna',
      recognize,
      close: vi.fn(async () => {}),
    },
    improveIssues: {
      failedPages: [1],
      unrecognizedPages: [],
      lowConfidencePages: [],
    },
  })
  expect(recognize.mock.calls[0][7]).toBe(0)
  expect(recognize.mock.calls[0][3]).toMatchObject({
    width: 200,
    height: 300,
  })
  expect(vi.mocked(storeUploadedPdfPageText).mock.calls[0][1]).toMatchObject({
    width: 300,
    height: 200,
    ocr: {textRotation: 90},
    blocks: [{bounds: [260, 20, 10, 100]}],
  })
})

it.each([
  ['Total 1200', 'Total 1201'],
  ['عدن ١٢\nصنعاء ٣٤', 'صنعاء ١٢\nعدن ٣٤'],
  ['A 12\nB', 'A\nB 12'],
  ['A 12\tB 34', 'B 12\tA 34'],
  ['عدن\t١٢\nصنعاء\t٣٤', 'صنعاء\t١٢\nعدن\t٣٤'],
  ['المبلغ -\u200f١٢', 'المبلغ +\u200f١٢'],
  ['المبلغ ١٢-', 'المبلغ ١٢+'],
  ['الرحلة XY - ١٢', 'الرحلة AB - ١٢'],
  ['عدن ١٢\nصنعاء ٣٤', 'عدن\nصنعاء ١٢ ٣٤'],
  ['12 34\n56', '12\n34 56'],
  ['12\t34 56', '12 34\t56'],
  ['المبلغ -١٢٫٥٠', 'المبلغ +١٢٫٥٠'],
  ['رقم الرحلة XY123', 'رقم الرحلة AB123'],
  ['Tax ۱۲٪', 'Tax ۱۲ percent'],
  ['12\n34', '1234'],
  ['Item 12 34', 'Item 1234'],
])('rejects changed values in %s even on longer retries', (before, after) => {
  const saved = layer(before, 0)
  saved.ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
  }
  expect(isPdfOcrPageImprovement(saved, {
    ...layer(after, 0),
    ocr: saved.ocr,
  })).toBe(false)
  expect(isPdfOcrPageImprovement(layer(before, 0), layer(after + ' extra', 1))).toBe(false)
})

it('keeps a changed amount out of storage and flags the page on a full retry', async () => {
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(layer('Total -١٢٫٥٠', 0))
  const result = await recognizePdfDocument(document, 'ara', { engine: engine('Total +١٢٫٥٠') })
  expect(result.issues.lowConfidencePages).toContain(1)
  expect(vi.mocked(storeUploadedPdfPageText).mock.calls.map(call => call[1].pageIndex)).toEqual([1, 2])
})

it('only adds quantities from new areas when all saved blocks still match', () => {
  const saved = layer('Invoice 12345\n', 0)
  const next = layer('Invoice 12345\n', 0)
  next.blocks.push({
    text: 'المبلغ ٦٨٫٥٠\n',
    order: 1,
    confidence: 0.9,
    bounds: [0, 20, 10, 10],
  })
  expect(isPdfOcrPageImprovement(saved, next)).toBe(true)
  next.ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
  }
  saved.blocks[0].confidence = null
  expect(isPdfOcrPageImprovement(saved, next)).toBe(true)
  saved.ocr = next.ocr
  expect(isPdfOcrPageImprovement(saved, next)).toBe(true)
  next.blocks[1].bounds[1] = 5
  expect(isPdfOcrPageImprovement(saved, next)).toBe(false)
  next.blocks[1].bounds[1] = 20
  next.blocks[0].text = 'Invoice 12346\n'
  expect(isPdfOcrPageImprovement(saved, next)).toBe(false)
})

it('persists a verified spaced Arabic reference repair only outside tables', async () => {
  const words = 'هذا النص يحتوي على أرقام الصفحات في الفهرس '
  const saved = layer(words + '١ ٢ ٣، ٤ ٥ ٦', 0)
  const next = layer(words + '١٢٣، ٤٥٦', 0)
  saved.ocr = next.ocr = {
    engine: 'myna',
    modelRevision: 'r',
    textRotation: 0,
  }
  vi.mocked(getUploadedPdfPageText).mockResolvedValueOnce(saved)
  await recognizePdfDocument(document, 'ara', {
    engine: {
      ...engine(),
      id: 'myna',
      recognize: async (_, index) => ({
        ...next,
        pageIndex: index,
      }),
    },
  })
  expect(vi.mocked(storeUploadedPdfPageText).mock.calls[0][1]).toEqual(next)
  saved.structure = { table: 1 }
  next.ocr.readingLayout = [{ kind: 'table' }]
  expect(isPdfOcrPageImprovement(saved, next)).toBe(false)
})

it.each([
  ['عدن', 'صنعاء', '١٢', true],
  ['Aden', 'Sanaa', '12', false],
] as const)('protects positioned Myna cells on retry for %s', (first, second, amount, rtl) => {
  function grid(rows: string[][]): PdfPageTextLayer {
    return {
      ...layer('', 0),
      ocr: {
        engine: 'myna',
        modelRevision: 'r',
        textRotation: 0,
        readingLayout: [{
          kind: 'table',
          value: {
            rows,
            rtl,
          },
        }],
      },
      blocks: rows.flatMap((row, i) => row.map((text, j) => ({
        text: text + '\n',
        order: i * 2 + j,
        confidence: null,
        bounds: [rtl ? 60 - j * 50 : j * 50, i * 20, 30, 10] as [number, number, number, number],
      }))),
    }
  }
  const rows = [[first, amount], [second, '34'], ['C', '56']]
  const saved = grid(rows)
  const swapped = grid([[second, amount], [first, '34'], rows[2]])
  expect(isPdfOcrPageImprovement(saved, swapped)).toBe(false)
  // The stored response includes counts and positioned lines, without images or rows.
  delete saved.ocr!.readingLayout
  saved.structure = { table: 1 }
  expect(isPdfOcrPageImprovement(saved, swapped)).toBe(false)
  expect(isPdfOcrPageImprovement(saved, grid(rows))).toBe(true)
  const added = grid([...rows, ['D', amount], ['E', amount]])
  expect(isPdfOcrPageImprovement(saved, added)).toBe(true)
  added.blocks[9].bounds = added.blocks[7].bounds
  expect(isPdfOcrPageImprovement(saved, added)).toBe(false)
  added.blocks[9].bounds = saved.blocks[1].bounds
  expect(isPdfOcrPageImprovement(saved, added)).toBe(false)
})
