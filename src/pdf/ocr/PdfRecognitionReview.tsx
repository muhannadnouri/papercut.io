import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import {
  openSourcePdf,
  renderPage,
} from '../../document-export/pdfNavigation'
import { normalizePageDigits } from '../../document-export/pdfPageSelection'
import { getUploadedPdfPageText } from '../../uploads/DocumentUploads'
import type { PdfRecognitionIssues } from './recognizePdf'
import './PdfRecognitionReview.css'

/** Navigate only affected pages. The cursor indexes the issue list while
 * page jumps and the original PDF use one-based document page numbers. */
export function PdfRecognitionReview({ documentUrl, issues, onClose }: {
  documentUrl: string
  issues: PdfRecognitionIssues
  onClose: () => void
}) {
  const { t } = useTranslation()
  const pages = useMemo(() => [...issues.failedPages, ...issues.unrecognizedPages, ...issues.lowConfidencePages]
    .sort((a, b) => a - b), [issues])
  const [index, setIndex] = useState(0)
  const [original, setOriginal] = useState(true)
  const [pdf, setPdf] = useState<PDFDocumentProxy | null>()
  const [target, setTarget] = useState('')
  const [miss, setMiss] = useState<number>()
  const hintId = useId()
  const position = useRef<HTMLDivElement>(null)
  const page = pages[index]
  const reason = issues.failedPages.includes(page) ? 'reader.pdf.pageFailed'
    : issues.unrecognizedPages.includes(page) ? 'reader.pdf.pageEmpty' : 'reader.pdf.partialExport'

  useEffect(() => {
    let current = true
    const loading = openSourcePdf(documentUrl)
    void loading.then(({ task }) => task.promise).then(result => {
      if (current) {
        setPdf(result)
      }
    }).catch(() => {
      if (current) {
        setPdf(null)
      }
    })
    return () => {
      current = false
      void loading.then(({ task }) => task.destroy()).catch(() => {})
    }
  }, [documentUrl])

  function navigate(next: number) {
    setIndex(next)
    setTarget('')
    setMiss(undefined)
  }

  const next = miss ? pages.findIndex(value => value > miss) : -1
  const nearby = next < 0 ? [pages.length - 1] : next === 0 ? [0] : [next - 1, next]
  return (
    <AppDialog className="pdf-review" title={t('reader.pdf.reviewText')} onCancel={onClose}
      actions={<button type="button" className="app-dialog-submit" onClick={onClose}>{t('common.done')}</button>}>
      <div className="pdf-review-toolbar">
        <div className="pdf-review-nav">
          {pages.length > 1 && <button type="button" className="app-dialog-cancel" aria-label={t('reader.pdf.previousFlagged')}
            disabled={index === 0} onClick={() => navigate(index - 1)}><ChevronIcon direction="end" className="pdf-review-previous" /></button>}
          <div role="status" aria-atomic="true" ref={position} tabIndex={-1}>
            <strong>{t('reader.pdf.pdfPage', { page })}</strong>
            {pages.length > 1 && <small>{t('reader.pdf.flaggedPosition', {
              current: index + 1,
              total: pages.length,
            })}</small>}
          </div>
          {pages.length > 1 && <button type="button" className="app-dialog-cancel" aria-label={t('reader.pdf.nextFlagged')}
            disabled={index === pages.length - 1} onClick={() => navigate(index + 1)}><ChevronIcon direction="end" /></button>}
        </div>
        {pdf && pages.length > 1 && <form onSubmit={event => {
          event.preventDefault()
          const digits = normalizePageDigits(target.trim())
          const number = /^\d+$/.test(digits) ? Number(digits) : 0
          const found = pages.indexOf(number)
          if (found >= 0) {
            navigate(found)
            position.current?.focus()
          } else {
            setMiss(number <= pdf.numPages ? number : 0)
          }
        }}>
          <label>{t('reader.pdf.goToPage')}
            <input inputMode="numeric" dir="ltr" value={target} aria-invalid={miss !== undefined}
              aria-describedby={miss !== undefined ? hintId : undefined}
              onChange={event => {
                setTarget(event.target.value)
                setMiss(undefined)
              }} />
          </label>
          <button className="app-dialog-cancel" type="submit">{t('reader.pdf.go')}</button>
        </form>}
        {pdf && miss !== undefined && <div className="pdf-review-hint" id={hintId} role="status">
          {miss === 0 ? t('reader.pdf.invalidPage', { total: pdf.numPages }) : <>
            {t('reader.pdf.notFlagged', { page: miss })}
            {nearby.map(i => <button key={i} type="button" className="app-dialog-cancel" onClick={() => {
              navigate(i)
              position.current?.focus()
            }}>
              {t('reader.pdf.pdfPage', { page: pages[i] })}
            </button>)}
          </>}
        </div>}
      </div>
      <p className="pdf-review-reason" role="status">{t(reason)}</p>
      {pdf ? <>
        <div className="pdf-review-switch">
          <button type="button" className="pdf-recognition-action" aria-pressed={original} onClick={() => setOriginal(true)}>{t('reader.pdf.original')}</button>
          <button type="button" className="pdf-recognition-action" aria-pressed={!original} onClick={() => setOriginal(false)}>{t('reader.pdf.recognized')}</button>
        </div>
        <Comparison pdf={pdf} key={page} documentUrl={documentUrl} page={page} original={original} />
      </> : <p role="status" aria-busy={pdf === undefined}>{t(pdf === null ? 'reader.pdf.reviewError' : 'reader.pdf.loading')}</p>}
    </AppDialog>
  )
}

function Comparison({ pdf, documentUrl, page, original }: {
  pdf: PDFDocumentProxy
  documentUrl: string
  page: number
  original: boolean
}) {
  const { t } = useTranslation()
  const [result, setResult] = useState<{ image: string | null;
    text: string | null }>()
  useEffect(() => {
    const abort = new AbortController()
    // A missing text layer should not prevent inspection of the original scan.
    void Promise.all([
      renderPage(pdf, page, abort.signal).catch(() => null),
      getUploadedPdfPageText(documentUrl, page - 1).then(layer =>
        layer.blocks.slice().sort((a, b) => a.order - b.order).map(block => block.text).join(''),
      ).catch(() => null),
    ]).then(([image, text]) => {
      if (!abort.signal.aborted) {
        setResult({
          image,
          text,
        })
      }
    })
    return () => abort.abort()
  }, [pdf, documentUrl, page])
  if (!result) {
    return <p role="status" aria-busy="true">{t('reader.pdf.loading')}</p>
  }
  return (
    <div className="pdf-review-panes">
      <section data-active={original}>
        <h3>{t('reader.pdf.original')}</h3>
        {result.image
          ? <img alt={t('reader.pdf.reviewPage', { page })} src={'data:image/jpeg;base64,' + result.image} />
          : <p>{t('reader.pdf.reviewError')}</p>}
      </section>
      <section data-active={!original}>
        <h3>{t('reader.pdf.recognized')}</h3>
        <p>{result.text ? result.text.split(/\r\n?|\n/).map((line, index) =>
          <span key={index} dir="auto">{line}</span>,
        ) : t(result.text === null ? 'reader.pdf.reviewError' : 'reader.pdf.pageEmpty')}</p>
      </section>
    </div>
  )
}
