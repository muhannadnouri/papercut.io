import {
  useEffect,
  useState,
} from 'react'
import {
  type UploadedDocumentTextStatus,
  uploadedPdfHasOcrText,
} from '../uploads/DocumentUploads'

export function usePdfReadingCopyAvailability(
  documentUrl: string,
  textStatus: UploadedDocumentTextStatus | undefined,
  busy: boolean,
) {
  const [available, setAvailable] = useState(false)
  useEffect(() => {
    if (busy || (textStatus !== 'ready' && textStatus !== 'recognition-available')) {
      return
    }
    let current = true
    const update = (hasText: boolean) => {
      if (current) {
        setAvailable(hasText)
      }
    }
    void uploadedPdfHasOcrText(documentUrl).then(update, () => update(false))
    return () => {
      current = false
    }
  }, [busy, documentUrl, textStatus])
  return available && !busy && (textStatus === 'ready' || textStatus === 'recognition-available')
}
