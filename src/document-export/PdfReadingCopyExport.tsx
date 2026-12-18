import {
  useId,
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import { ExportIcon } from '../components/icons'
import type { ActionNoticeState } from '../hooks/useActionNotice'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl, onNotice }: {
  documentUrl: string
  onNotice: (notice: ActionNoticeState) => void
}) {
  const { t } = useTranslation()
  const descriptionId = useId()
  const [saving, setSaving] = useState(false)

  async function exportCopy() {
    setSaving(true)
    try {
      if (await invoke<boolean>('export_pdf_reading_copy', { documentUrl })) {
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
    </div>
  )
}
