import {
  useState,
} from 'react'
import { invoke } from '@tauri-apps/api/core'
import { useTranslation } from 'react-i18next'
import { ExportIcon } from '../components/icons'
import './PdfReadingCopyExport.css'

export function PdfReadingCopyExport({ documentUrl }: { documentUrl: string }) {
  const { t } = useTranslation()
  const [state, setState] = useState<'idle' | 'saving' | 'saved' | 'failed'>('idle')
  async function exportCopy() {
    setState('saving')
    try {
      const saved = await invoke<boolean>('export_pdf_reading_copy', { documentUrl })
      setState(saved ? 'saved' : 'idle')
    } catch {
      setState('failed')
    }
  }

  return (
    <div className="pdf-recognition-reading-copy">
      <p>{t('reader.pdf.readingCopyExportDescription')}</p>
      <div className="pdf-recognition-prompt-actions">
        <button type="button" className="pdf-recognition-prompt-export"
          disabled={state === 'saving'} onClick={() => void exportCopy()}>
          <ExportIcon className="pdf-recognition-icon" />
          {t(state === 'saving' ? 'common.exporting' : 'reader.pdf.exportReadingCopy')}
        </button>
      </div>
      {state === 'saved' && <p role="status">{t('reader.pdf.readingCopyExported')}</p>}
      {state === 'failed' && <p role="alert">{t('reader.pdf.readingCopyExportFailed')}</p>}
    </div>
  )
}
