import {
  useEffect,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import { AppDialog } from '../../components/AppDialog/AppDialog'
import { ChevronIcon } from '../../components/ChevronIcon/ChevronIcon'
import {
  openSourcePdf,
  renderPage,
} from '../../document-export/pdfNavigation'
import { getUploadedPdfPageText } from '../../uploads/DocumentUploads'
import type { PdfRecognitionIssues } from './recognizePdf'
import './PdfRecognitionReview.css'

export function PdfRecognitionReview({ documentUrl, issues, initialPage, onClose }: {
  documentUrl: string
  issues: PdfRecognitionIssues
  initialPage: number
  onClose: () => void
}) {
  const { t } = useTranslation()
  const pages = [...issues.failedPages, ...issues.unrecognizedPages, ...issues.lowConfidencePages].sort((a, b) => a - b)
  const [page, setPage] = useState(initialPage)
  const index = pages.indexOf(page)
  const [source, setSource] = useState<Awaited<ReturnType<typeof openSourcePdf>> | null>()
  useEffect(() => {
    let current = true
    const loading = openSourcePdf(documentUrl)
    void loading.then(result => {
      if (current) {
        setSource(result)
      }
    }).catch(() => {
      if (current) {
        setSource(null)
      }
    })
    return () => {
      current = false
      void loading.then(({ task }) => task.destroy()).catch(() => {})
    }
  }, [documentUrl])
  return (
    <AppDialog className="pdf-review" title={t('reader.pdf.reviewText')} onCancel={onClose}
      actions={<button type="button" className="app-dialog-submit" onClick={onClose}>{t('common.done')}</button>}>
      <div className="pdf-review-nav">
        <button type="button" className="app-dialog-cancel" aria-label={t('reader.pdf.previousPage')}
          disabled={index <= 0} onClick={() => setPage(pages[index - 1])}><ChevronIcon direction="end" className="pdf-review-previous" /></button>
        <span role="status">{t('reader.pdf.reviewPage', { page })} · {index + 1} / {pages.length}</span>
        <button type="button" className="app-dialog-cancel" aria-label={t('reader.pdf.nextPage')}
          disabled={index >= pages.length - 1} onClick={() => setPage(pages[index + 1])}><ChevronIcon direction="end" /></button>
      </div>
      <Comparison source={source} key={page} documentUrl={documentUrl} page={page} />
    </AppDialog>
  )
}

function Comparison({ source, documentUrl, page }: { source?: Awaited<ReturnType<typeof openSourcePdf>> | null;
  documentUrl: string;
  page: number }) {
  const { t } = useTranslation()
  const [result, setResult] = useState<{ image: string;
    text: string } | null>()
  const [original, setOriginal] = useState(true)
  useEffect(() => {
    if (!source) {
      return
    }
    const abort = new AbortController()
    const image = source.task.promise.then(pdf => renderPage(pdf, page, abort.signal))
    void Promise.all([image, getUploadedPdfPageText(documentUrl, page - 1)])
      .then(([image, layer]) => {
        if (!abort.signal.aborted) {
          setResult({
            image,
            text: layer.blocks.slice().sort((a, b) => a.order - b.order).map(block => block.text).join(''),
          })
        }
      }).catch(() => {
        if (!abort.signal.aborted) {
          setResult(null)
        }
      })
    return () => {
      abort.abort()
    }
  }, [source, documentUrl, page])
  if (!result || source === null) {
    const failed = result === null || source === null
    return <p role="status" aria-busy={!failed}>{t(failed ? 'reader.pdf.reviewError' : 'reader.pdf.loading')}</p>
  }
  return (
    <>
      <div className="pdf-review-switch">
        <button type="button" className="pdf-recognition-action" aria-pressed={original} onClick={() => setOriginal(true)}>{t('reader.pdf.original')}</button>
        <button type="button" className="pdf-recognition-action" aria-pressed={!original} onClick={() => setOriginal(false)}>{t('reader.pdf.recognized')}</button>
      </div>
      <div className="pdf-review-panes">
        <section data-active={original}>
          <h3>{t('reader.pdf.original')}</h3>
          <img alt={t('reader.pdf.reviewPage', { page })} src={'data:image/jpeg;base64,' + result.image} />
        </section>
        <section data-active={!original}>
          <h3>{t('reader.pdf.recognized')}</h3>
          <p dir="auto">{result.text || t('library.status.recognitionUnrecognizedPages')}</p>
        </section>
      </div>
    </>
  )
}
