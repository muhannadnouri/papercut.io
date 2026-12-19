import {
  useId,
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import { ExportIcon } from '../components/icons'
import type { ActionNoticeState } from '../hooks/useActionNotice'
import { readPdfNavigation } from './pdfNavigation'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl, onNotice }: {
  documentUrl: string
  onNotice: (notice: ActionNoticeState) => void
}) {
  const { t } = useTranslation()
  const descriptionId = useId()
  const layoutId = useId()
  const [saving, setSaving] = useState(false)
  const [continuous, setContinuous] = useState(false)
  const [showSourcePageLinks, setShowSourcePageLinks] = useState(true)

  async function exportCopy() {
    setSaving(true)
    try {
      const navigation = await readPdfNavigation(documentUrl)
      if (await invoke<boolean>('export_pdf_reading_copy', {
        documentUrl,
        options: {
          continuous,
          showSourcePageLinks,
          ...(navigation ? { navigation } : {}),
        },
      })) {
        onNotice({
          status: 'success',
          message: t('reader.pdf.readingCopyExported'),
        })
      }
    } catch {
      onNotice({
        status: 'error',
        message: t('reader.pdf.readingCopyExportFailed'),
      })
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="pdf-recognition-reading-copy">
      <button type="button" className="pdf-recognition-action pdf-recognition-prompt-export"
        aria-describedby={descriptionId} disabled={saving} onClick={() => void exportCopy()}>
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
      </details>
    </div>
  )
}
