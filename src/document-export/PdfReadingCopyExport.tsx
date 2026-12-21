import {
  useId,
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import '../components/AppDialog/AppDialog.css'
import { AppDialog } from '../components/AppDialog/AppDialog'
import { ExportIcon } from '../components/icons'
import type { ActionNoticeState } from '../hooks/useActionNotice'
import {
  readPdfNavigation,
  readPdfPageImages,
} from './pdfNavigation'
import { parseReadingCopyPages } from './pdfPageSelection'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl, pageCount, partial, onCancel, onNotice }: {
  documentUrl: string
  pageCount?: number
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
  const [saving, setSaving] = useState(false)
  const [continuous, setContinuous] = useState(false)
  const [showSourcePageLinks, setShowSourcePageLinks] = useState(false)
  const [selectPages, setSelectPages] = useState(false)
  const [range, setRange] = useState('')
  const [includeImages, setIncludeImages] = useState(true)
  const selected = selectPages && pageCount ? parseReadingCopyPages(range, pageCount) : undefined
  const invalidRange = selectPages && !selected
  const remaining = selected && pageCount ? pageCount - selected.length : 0
  const hasRangeError = invalidRange && range.trim().length > 0

  async function exportCopy() {
    setSaving(true)
    try {
      const navigation = await readPdfNavigation(documentUrl, selected)
      const skippedImages = selected && includeImages && pageCount && remaining > 0
        ? await readPdfPageImages(documentUrl, pageCount, selected)
        : undefined
      const saved = await invoke<{ exceedsImportLimit: boolean } | null>('export_pdf_reading_copy', {
        documentUrl,
        options: {
          continuous,
          showSourcePageLinks,
          ...(selected ? { selectedPages: selected } : {}),
          ...(skippedImages ? { skippedImages } : {}),
          ...(navigation ? { navigation } : {}),
        },
      })
      if (saved) {
        onNotice({
          status: 'success',
          message: t(saved.exceedsImportLimit ? 'reader.pdf.exportBrowserOnly' : 'reader.pdf.readingCopyExported'),
        })
      }
    } catch (error) {
      console.warn('PDF export failed', error)
      const reason = String(error)
      const message = error instanceof RangeError ? 'reader.pdf.readingCopyImageLimitExceeded'
        : reason.includes('exceeds the export limit') ? 'reader.pdf.exportTooLarge'
          : reason.includes('No finalized text') ? 'reader.pdf.exportNoText'
            : reason.includes('Could not save the export') ? 'reader.pdf.exportSaveFailed'
              : 'reader.pdf.readingCopyExportFailed'
      onNotice({
        status: 'error',
        message: t(message),
      })
    } finally {
      setSaving(false)
    }
  }

  return (
    <AppDialog title={t('reader.pdf.readingCopyExportOptions')} onCancel={onCancel} navigationDisabled={saving}
      actions={<>
        <button type="button" className="app-dialog-cancel" disabled={saving} onClick={onCancel}>{t('common.cancel')}</button>
        <button type="button" className="app-dialog-submit pdf-recognition-prompt-export"
          aria-describedby={descriptionId} disabled={saving || invalidRange} onClick={() => void exportCopy()}>
          <ExportIcon className="pdf-recognition-icon" />
          {t(saving ? 'common.exporting' : 'reader.pdf.exportReadingCopy')}
        </button>
      </>}>
      <div className="pdf-recognition-reading-copy">
        {partial && <p>{t('reader.pdf.partialExport')}</p>}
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
                <p role="status" className={hasRangeError ? 'pdf-reading-copy-range-error' : undefined}>{selected
                  ? t(remaining > 0
                    ? includeImages ? 'reader.pdf.readingCopySummaryImages' : 'reader.pdf.readingCopySummaryOmitted'
                    : 'reader.pdf.readingCopySelectedCount', {
                    selected: selected.length,
                    total: pageCount,
                    remaining,
                  })
                  : t(hasRangeError ? 'reader.pdf.readingCopyInvalidRange' : 'reader.pdf.readingCopyRangeHint', { total: pageCount })}</p>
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
