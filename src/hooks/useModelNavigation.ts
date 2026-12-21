import { useState } from 'react'
import type { ModelSection } from '../components/ManageModelsDialog'

/**
 * Several entry points share one model category. Keep the origin until Back
 * so a suspended translation dialog resumes with its draft intact. Setup panels
 * that unmount instead use counters so consecutive visits both trigger a reopen.
 */
export function useModelNavigation(inReader: boolean, setSettingsOpen: (open: boolean) => void, setSearchSettingsOpen: (open: boolean) => void) {
  const [modelsOrigin, setModelsOrigin] = useState<ModelSection | 'settings' | 'reader-translation' | 'text-translation' | null>(null)
  const [reopenSetupRequest, setReopenSetupRequest] = useState(0)
  const [reopenAudioSetupRequest, setReopenAudioSetupRequest] = useState(0)
  const [readerAudioSetupOpen, setReaderAudioSetupOpen] = useState(false)
  const initialSection: ModelSection | undefined = !modelsOrigin || modelsOrigin === 'settings' ? undefined
    : modelsOrigin === 'reader-translation' || modelsOrigin === 'text-translation' ? 'translation' : modelsOrigin
  function returnFromModels() {
    switch (modelsOrigin) {
      case 'search':
        setSettingsOpen(true)
        setSearchSettingsOpen(true)
        break
      case 'settings':
        setSettingsOpen(true)
        break
      case 'audio':
        if (inReader) {
          setReaderAudioSetupOpen(true)
        } else {
          setReopenAudioSetupRequest(value => value + 1)
        }
        break
      case 'translation':
        setReopenSetupRequest(value => value + 1)
        break
      case 'reader-translation':
      case 'text-translation':
        // Clearing the origin resumes the suspended dialog with its existing draft.
        break
    }
    setModelsOrigin(null)
  }
  return {
    modelsOrigin,
    setModelsOrigin,
    reopenSetupRequest,
    reopenAudioSetupRequest,
    readerAudioSetupOpen,
    setReaderAudioSetupOpen,
    returnFromModels,
    initialSection,
  }
}
