import {
  useId,
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import { ExportIcon } from '../components/icons'
import type { ActionNoticeState } from '../hooks/useActionNotice'
import {
  readPdfNavigation,
  readPdfPageImages,
} from './pdfNavigation'
import { parseReadingCopyPages } from './pdfPageSelection'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl, pageCount, onNotice }: {
  documentUrl: string
  pageCount?: number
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

  async function exportCopy() {
    setSaving(true)
    try {
      const navigation = await readPdfNavigation(documentUrl)
      const skippedImages = selected && includeImages && pageCount && selected.length < pageCount
        ? await readPdfPageImages(documentUrl, pageCount, selected)
        : undefined
      if (await invoke<boolean>('export_pdf_reading_copy', {
        documentUrl,
        options: {
          continuous,
          showSourcePageLinks,
          ...(selected ? { selectedPages: selected } : {}),
          ...(skippedImages ? { skippedImages } : {}),
          ...(navigation ? { navigation } : {}),
        },
      })) {
        onNotice({
          status: 'success',
          message: t('reader.pdf.readingCopyExported'),
        })
      }
    } catch (error) {
      onNotice({
        status: 'error',
        message: t(error instanceof RangeError
          ? 'reader.pdf.readingCopyImageLimitExceeded'
          : 'reader.pdf.readingCopyExportFailed'),
      })
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="pdf-recognition-reading-copy">
      <button type="button" className="pdf-recognition-action pdf-recognition-prompt-export"
        aria-describedby={descriptionId} disabled={saving || invalidRange} onClick={() => void exportCopy()}>
        <ExportIcon className="pdf-recognition-icon" />
        {t(saving ? 'common.exporting' : 'reader.pdf.exportReadingCopy')}
      </button>
      <p id={descriptionId}>{t('reader.pdf.readingCopyExportDescription')}</p>
      <details className="pdf-reading-copy-options">
        <summary>{t('reader.pdf.readingCopyExportOptions')}</summary>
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
            <input type="checkbox" checked={showSourcePageLinks}
              onChange={event => setShowSourcePageLinks(event.target.checked)} />
            {t('reader.pdf.readingCopySourcePageLinks')}
          </label>
        </fieldset>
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
                <p id={`${rangeId}-hint`} role="status">{selected
                  ? t('reader.pdf.readingCopySelectedCount', {
                    selected: selected.length,
                    total: pageCount,
                  })
                  : t('reader.pdf.readingCopyRangeHint', { total: pageCount })}</p>
                {selected?.length !== pageCount && (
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
      </details>
    </div>
  )
}
