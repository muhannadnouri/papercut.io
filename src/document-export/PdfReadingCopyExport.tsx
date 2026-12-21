import {
  useEffect,
  useId,
  useRef,
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import '../components/AppDialog/AppDialog.css'
import { AppDialog } from '../components/AppDialog/AppDialog'
import { ExportIcon } from '../components/icons'
import type { ActionNoticeState } from '../hooks/useActionNotice'
import { throwIfPdfAborted } from '../pdf/pdfAbort'
import {
  readPdfNavigation,
  readPdfPageImages,
} from './pdfNavigation'
import { parseReadingCopyPages } from './pdfPageSelection'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl, pageCount, imageOnly, partial, onCancel, onNotice }: {
  documentUrl: string
  pageCount?: number
  imageOnly?: boolean
  partial?: boolean
  onCancel: () => void
  onNotice: (notice: ActionNoticeState) => void
}) {
  const { t } = useTranslation()
  const descriptionId = useId()
  const layoutId = useId()
  const selectionId = useId()
  const skippedId = useId()
  const rangeId = useId()
  const preparation = useRef<AbortController | null>(null)
  useEffect(() => () => preparation.current?.abort(), [])
  const [phase, setPhase] = useState<'idle' | 'preparing' | 'saving'>('idle')
  const [completed, setCompleted] = useState(0)
  const [failure, setFailure] = useState('')
  const saving = phase !== 'idle'

  const [continuous, setContinuous] = useState(false)
  const [showSourcePageLinks, setShowSourcePageLinks] = useState(false)
  const [selectPages, setSelectPages] = useState(false)
  const [range, setRange] = useState('')
  const [includeImages, setIncludeImages] = useState(true)
  const selected = selectPages && pageCount ? parseReadingCopyPages(range, pageCount) : undefined
  const invalidRange = selectPages && !selected
  const remaining = selected && pageCount ? pageCount - selected.length : 0
  const hasRangeError = invalidRange && range.trim().length > 0

  const renderUnselected = includeImages && remaining > 0

  function rangeFeedback() {
    if (!selected) {
      return t(hasRangeError ? 'reader.pdf.readingCopyInvalidRange' : 'reader.pdf.readingCopyRangeHint', { total: pageCount })
    }
    const summary = includeImages ? 'reader.pdf.readingCopySummaryImages' : 'reader.pdf.readingCopySummaryOmitted'
    return t(remaining ? summary : 'reader.pdf.readingCopySelectedCount', {
      selected: selected.length,
      total: pageCount,
      remaining,
    })
  }

  function cancel() {
    if (preparation.current) {
      preparation.current.abort()
    } else if (!saving) {
      onCancel()
    }
  }

  // PDF.js work is interruptible. Once native code owns the save picker and
  // destination, wait for its result so Cancel can never imply a write stopped.
  async function exportCopy() {
    const controller = new AbortController()
    const { signal } = controller
    preparation.current = controller
    setFailure('')
    setCompleted(0)
    setPhase('preparing')
    let imageStage: string | undefined
    try {
      const navigation = await readPdfNavigation(documentUrl, selected, signal)
      throwIfPdfAborted(signal)
      if (selected && pageCount && renderUnselected) {
        await readPdfPageImages(documentUrl, pageCount, selected, signal, async (page, jpeg) => {
          imageStage = await invoke<string>('stage_pdf_page_image', {
            stage: imageStage,
            page,
            jpeg,
          })
          setCompleted(count => count + 1)
        })
      }
      throwIfPdfAborted(signal)
      preparation.current = null
      setPhase('saving')
      const saved = await invoke<{ exceedsImportLimit: boolean } | null>('export_pdf_reading_copy', {
        documentUrl,
        options: {
          continuous,
          showSourcePageLinks,
          ...(selected ? { selectedPages: selected } : {}),
          ...(imageStage ? { imageStage } : {}),
          ...(navigation ? { navigation } : {}),
        },
      })
      imageStage = undefined
      if (saved) {
        onNotice({
          status: 'success',
          message: t(saved.exceedsImportLimit ? 'reader.pdf.exportBrowserOnly' : 'reader.pdf.readingCopyExported'),
        })
      }
    } catch (error) {
      if (signal.aborted) {
        return
      }
      console.warn('PDF export failed', error)
      const reason = String(error)
      const message = error instanceof RangeError ? 'reader.pdf.readingCopyImageLimitExceeded'
        : reason.includes('exceeds the export limit') ? 'reader.pdf.exportTooLarge'
          : reason.includes('No finalized text') ? 'reader.pdf.exportNoText'
            : reason.includes('Could not save the export') ? 'reader.pdf.exportSaveFailed'
              : 'reader.pdf.readingCopyExportFailed'
      setFailure(t(message))
    } finally {
      if (imageStage) {
        await invoke('discard_pdf_page_images', { stage: imageStage }).catch(error => console.warn('PDF export cleanup failed', error))
      }
      preparation.current = null
      setPhase('idle')
    }
  }

  return (
    <AppDialog title={t('reader.pdf.readingCopyExportOptions')} onCancel={cancel} navigationDisabled={phase === 'saving'}
      actions={<>
        <button type="button" className="app-dialog-cancel" disabled={phase === 'saving'} onClick={cancel}>{t('common.cancel')}</button>
        <button type="button" className="app-dialog-submit pdf-recognition-prompt-export"
          aria-describedby={descriptionId} disabled={saving || invalidRange} onClick={() => void exportCopy()}>
          <ExportIcon className="pdf-recognition-icon" />
          {t(saving ? 'common.exporting' : 'reader.pdf.exportReadingCopy')}
        </button>
      </>}>
      <div className="pdf-recognition-reading-copy">
        {failure && <p role="alert" className="pdf-reading-copy-range-error">{failure}</p>}
        {phase === 'preparing' && renderUnselected && (
          <div className="pdf-recognition-progress" role="progressbar" aria-label={t('reader.pdf.readingCopyIncludeImages')}
            aria-valuenow={completed} aria-valuemax={remaining}>
            <span style={{ width: completed * 100 / remaining + '%' }} />
          </div>
        )}
        {partial && <p>{t(imageOnly ? 'reader.pdf.imageOnlyExport' : 'reader.pdf.partialExport')}</p>}
        <p id={descriptionId}>{t('reader.pdf.readingCopyExportDescription')}</p>
        {pageCount && pageCount > 0 ? (
          <fieldset disabled={saving}>
            <legend>{t('reader.pdf.readingCopyPageSelection')}</legend>
            <label><input type="radio" name={selectionId} checked={!selectPages} onChange={() => setSelectPages(false)} />{t('reader.pdf.readingCopyAllPages')}</label>
            <label><input type="radio" name={selectionId} checked={selectPages} onChange={() => setSelectPages(true)} />{t('reader.pdf.readingCopySelectedPages')}</label>
            {selectPages && (
              <div className="pdf-reading-copy-range">
                <label htmlFor={rangeId}>{t('reader.pdf.readingCopyPageRange')}</label>
                <input id={rangeId} type="text" value={range} placeholder="1–5, 8"
                  aria-invalid={invalidRange || undefined} aria-describedby={`${rangeId}-hint`}
                  onChange={event => setRange(event.target.value)} />
                <span id={`${rangeId}-hint`} hidden>{t('reader.pdf.readingCopyRangeHint', { total: pageCount })}</span>
                <p role="status" className={hasRangeError ? 'pdf-reading-copy-range-error' : undefined}>{rangeFeedback()}</p>
                {remaining > 0 && (
                  <fieldset>
                    <legend>{t('reader.pdf.readingCopyUnselectedPages')}</legend>
                    <label><input type="radio" name={skippedId} checked={includeImages} onChange={() => setIncludeImages(true)} />{t('reader.pdf.readingCopyIncludeImages')}</label>
                    <label><input type="radio" name={skippedId} checked={!includeImages} onChange={() => setIncludeImages(false)} />{t('reader.pdf.readingCopyOmit')}</label>
                    {includeImages && <p>{t('reader.pdf.readingCopyImageLimitations')}</p>}
                  </fieldset>
                )}
              </div>
            )}
          </fieldset>
        ) : null}
        <fieldset disabled={saving}>
          <legend>{t('reader.pdf.readingCopyLayout')}</legend>
          <label>
            <input type="radio" name={layoutId} checked={!continuous} onChange={() => setContinuous(false)} />
            {t('reader.pdf.readingCopyPageByPage')}
          </label>
          <label>
            <input type="radio" name={layoutId} checked={continuous} onChange={() => setContinuous(true)} />
            {t('reader.pdf.readingCopyContinuous')}
          </label>
          <label className="pdf-reading-copy-source-links">
            <input type="checkbox" checked={showSourcePageLinks} onChange={event => setShowSourcePageLinks(event.target.checked)} disabled={saving} />
            {t('reader.pdf.readingCopySourcePageLinks')}
          </label>
        </fieldset>
      </div>
    </AppDialog>
  )
}
