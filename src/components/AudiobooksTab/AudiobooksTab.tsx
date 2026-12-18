import type { ComponentProps } from 'react'
import { AudiobooksPanel } from '../../tts/components/AudiobooksPanel'
import { TtsDiagnosticsPanel } from '../../tts/components/TtsDiagnosticsPanel'

type AudiobooksPanelProps = ComponentProps<typeof AudiobooksPanel>
type AudioSetupProps = Omit<AudiobooksPanelProps['audioSetup'], 'debugEnabled' | 'onDiagnosticsChange'>

interface AudiobooksTabProps {
  reopenSetupRequest?: number
  audiobooksPanelProps: Omit<
    AudiobooksPanelProps,
    'audioSetup' | 'documentOpening' | 'importState' | 'onImportAudiobook' | 'onOpenSaved'
  >
  audioSetupProps: AudioSetupProps
  audiobookImport: AudiobooksPanelProps['importState']
  documentOpening: boolean
  ttsDiagnosticsEnabled: boolean
  onDiagnosticsChange: (enabled: boolean) => void
  onImportAudiobook: AudiobooksPanelProps['onImportAudiobook']
  onOpenSaved: AudiobooksPanelProps['onOpenSaved']
}

export function AudiobooksTab({
  reopenSetupRequest,
  audiobooksPanelProps,
  audioSetupProps,
  audiobookImport,
  documentOpening,
  ttsDiagnosticsEnabled,
  onDiagnosticsChange,
  onImportAudiobook,
  onOpenSaved,
}: AudiobooksTabProps) {
  return (
    <section className="tab-panel" role="tabpanel" aria-label="Audiobooks" data-tab="audiobooks">
      <TtsDiagnosticsPanel enabled={ttsDiagnosticsEnabled} />

      <AudiobooksPanel
        {...audiobooksPanelProps}
        reopenSetupRequest={reopenSetupRequest}
        audioSetup={{
          ...audioSetupProps,
          debugEnabled: ttsDiagnosticsEnabled,
          onDiagnosticsChange,
        }}
        importState={audiobookImport}
        documentOpening={documentOpening}
        onImportAudiobook={onImportAudiobook}
        onOpenSaved={onOpenSaved}
      />
    </section>
  )
}
