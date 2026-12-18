import {
  useEffect,
  useId,
  useState,
} from 'react'
import {
  Button,
  Dialog,
  DialogTrigger,
  Heading,
  Popover,
} from 'react-aria-components'
import type { TFunction } from 'i18next'
import { useTranslation } from 'react-i18next'
import {
  CloseIcon,
  RetryIcon,
  StopIcon,
} from '../components/icons'
import { WarningIcon } from '../components/WarningIcon/WarningIcon'
import {
  connectCast,
  disconnectCast,
  dismissCastError,
  rejoinCast,
  retryCast,
  startCastDiscovery,
  stopCastDiscovery,
  useCastSession,
  type CastSessionState,
} from './useCastSession'
import {
  setTvBackground,
  useTvBackground,
} from './tvBackground'
import '../components/AppSwitch/AppSwitch.css'
import './CastButton.css'

interface CastButtonProps {
  /** A fully saved audiobook is selected; only saved audio can be cast. */
  canCast: boolean
}

/**
 * The cast button and its device picker, following Google's Cast design checklist:
 * the standard Cast icon in four states (idle, connecting, connected, error), one
 * tap to open the picker, device names as the user set them, and an always-visible
 * way to stop. Status changes are announced politely for screen readers.
 *
 * Searching only runs while the picker is open, so the app does not keep browsing
 * the network in the background.
 */
export function CastButton({ canCast }: CastButtonProps) {
  const session = useCastSession()
  useEffect(rejoinCast, [])

  // Keep Stop and Cancel reachable if the reader changes while casting.
  const hasActiveSession = session.phase === 'connecting' || session.phase === 'connected' || session.retrying
  if (!canCast && !hasActiveSession) {
    return null
  }

  return <CastButtonControl session={session} />
}

function CastButtonControl({ session }: { session: CastSessionState }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const headingId = useId()

  useEffect(() => {
    if (!open) {
      return
    }
    startCastDiscovery()
    return stopCastDiscovery
  }, [open])

  const device = session.device?.name ?? ''
  const label = buttonLabel(session, t)
  return (
    <DialogTrigger isOpen={open} onOpenChange={setOpen}>
      <span className="cast-trigger" title={label}>
        <Button className={'audio-icon-btn cast-button cast-' + session.phase} aria-label={label}>
          <CastIcon connected={session.phase === 'connected'} />
        </Button>
        <span className="cast-announcer" role="status" aria-live="polite">
          {session.phase === 'connecting' && t('cast.connecting', { device })}
          {session.phase === 'connected' && t('cast.connected', { device })}
          {session.phase === 'error' && errorText(session, t)}
        </span>
      </span>
      <Popover className="cast-popover" placement="bottom end" offset={6} containerPadding={8} shouldFlip>
        <Dialog className="cast-panel" aria-labelledby={headingId}>
          {({ close }) => (
            <>
              <header className="cast-header">
                <Heading slot="title" id={headingId}>{t('cast.title')}</Heading>
              </header>
              <div className="cast-body">
                <CastPickerBody session={session} close={close} />
              </div>
              <TvBackgroundSettings />
              <p className="cast-privacy">{t('cast.privacy')}</p>
            </>
          )}
        </Dialog>
      </Popover>
    </DialogTrigger>
  )
}

function buttonLabel(session: CastSessionState, t: TFunction): string {
  const device = session.device?.name ?? ''
  switch (session.phase) {
    case 'connecting':
      return t('cast.connecting', { device })
    case 'connected':
      return t('cast.connected', { device })
    case 'error':
      return t('cast.button.error')
    default:
      return t('cast.title')
  }
}

function errorText(session: CastSessionState, t: TFunction): string {
  const device = session.device?.name ?? ''
  switch (session.error) {
    case 'lost':
      return t('cast.errorLost', { device })
    case 'connect':
      return t('cast.errorConnect', { device })
    case 'unsupported':
      return t('cast.unsupported')
    default:
      return t('cast.discoveryFailed')
  }
}

/**
 * What the picker shows, in priority order: the active session (with Stop), a
 * session error (with Try again), or the device list.
 */
function CastPickerBody({ session, close }: {
  session: CastSessionState
  close: () => void
}) {
  const { t } = useTranslation()
  const device = session.device
  if ((session.phase === 'connected' || session.phase === 'connecting') && device) {
    return (
      <div className="cast-active">
        <p className="cast-status">
          {session.phase === 'connecting' && <span className="spinner" aria-hidden="true" />}
          <strong>{t(session.phase === 'connected' ? 'cast.connected' : 'cast.connecting', { device: device.name })}</strong>
        </p>
        {session.phase === 'connected' && <p className="cast-hint">{t('cast.connectedHint')}</p>}
        {session.phase === 'connected' && (session.sending || session.held) && (
          <p className="cast-hint" role="status">{t(session.held ? 'cast.held' : 'cast.sending')}</p>
        )}
        <Button
          className="cast-action cast-action-stop"
          onPress={() => {
            close()
            void disconnectCast()
          }}
        >
          {session.phase === 'connected' ? <StopIcon className="cast-action-icon" /> : <CloseIcon className="cast-action-icon" />}
          {t(session.phase === 'connected' ? 'cast.stop' : 'cast.cancel')}
        </Button>
      </div>
    )
  }

  if (session.phase === 'error' && (session.error === 'connect' || session.error === 'lost') && device) {
    if (session.retrying) {
      return (
        <p className="cast-status" role="status">
          <span className="spinner" aria-hidden="true" />
          <span>{t('cast.searching')}</span>
        </p>
      )
    }
    return (
      <div className="cast-active">
        <p className="cast-status cast-error" role="alert"><WarningIcon />{errorText(session, t)}</p>
        <div className="cast-actions">
          <Button className="cast-action" onPress={() => retryCast(device)}>
            <RetryIcon className="cast-action-icon" />
            {t('cast.retry')}
          </Button>
          <Button className="cast-action cast-action-quiet" onPress={dismissCastError}>
            <CloseIcon className="cast-action-icon" />
            {t('cast.dismiss')}
          </Button>
        </div>
      </div>
    )
  }

  const discovery = session.discovery
  if (session.error === 'unsupported' || discovery?.status === 'unsupported') {
    return <p className="cast-hint">{t('cast.unsupported')}</p>
  }
  if (discovery?.status === 'denied') {
    return <p className="cast-hint cast-error">{t('cast.denied')}</p>
  }
  const devices = discovery?.devices ?? []
  // `limited` (too many services) still keeps the devices it found: list those.
  const limitedEmpty = discovery?.status === 'limited' && devices.length === 0
  if (session.error === 'discovery' || discovery?.status === 'unavailable' || limitedEmpty) {
    return <p className="cast-hint cast-error">{t('cast.discoveryFailed')}</p>
  }

  const searching = !discovery || discovery.status === 'starting' || discovery.status === 'searching'
  return (
    <>
      {devices.length > 0 && (
        <ul className="cast-devices" aria-label={t('cast.devices')}>
          {devices.map((found) => (
            <li key={found.id}>
              <Button
                className="cast-device"
                onPress={() => {
                  close()
                  void connectCast(found)
                }}
              >
                <CastIcon connected={false} />
                <span className="cast-device-text">
                  <span className="cast-device-name" dir="auto">{found.name}</span>
                  {found.model && <small dir="auto">{found.model}</small>}
                </span>
              </Button>
            </li>
          ))}
        </ul>
      )}
      <p className="cast-status" role="status">
        {searching && <span className="spinner" aria-hidden="true" />}
        <span>{searching ? t('cast.searching') : (devices.length === 0 ? t('cast.noDevices') : '')}</span>
      </p>
    </>
  )
}

/**
 * The TV background switches: show the app's dot wave, and let it drift. Same
 * switch as the Playback menu. Animation is off and disabled while the wave is
 * hidden. Changes save at once and reach an active cast on the next poll.
 */
function TvBackgroundSettings() {
  const { t } = useTranslation()
  const background = useTvBackground()
  const titleId = useId()
  return (
    <div className="cast-settings" role="group" aria-labelledby={titleId}>
      <span id={titleId} className="cast-settings-title">{t('cast.background.title')}</span>
      <label className="cast-switch-row">
        <span>{t('cast.background.show')}</span>
        <span className="app-switch">
          <input
            type="checkbox"
            role="switch"
            checked={background.show}
            onChange={(event) => setTvBackground({ show: event.target.checked })}
          />
          <span aria-hidden="true" />
        </span>
      </label>
      <label className="cast-switch-row">
        <span>{t('cast.background.animate')}</span>
        <span className="app-switch">
          <input
            type="checkbox"
            role="switch"
            checked={background.show && background.animate}
            disabled={!background.show}
            onChange={(event) => setTvBackground({ animate: event.target.checked })}
          />
          <span aria-hidden="true" />
        </span>
      </label>
    </div>
  )
}

/** Google's Cast icon (Material Icons, Apache 2.0); connected fills the screen. */
function CastIcon({ connected }: { connected: boolean }) {
  return (
    <svg className="audio-icon cast-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M21 3H3c-1.1 0-2 .9-2 2v3h2V5h18v14h-7v2h7c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2z" />
      <path className="cast-arc cast-arc-1" d="M1 18v3h3c0-1.66-1.34-3-3-3z" />
      <path className="cast-arc cast-arc-2" d="M1 14v2c2.76 0 5 2.24 5 5h2c0-3.87-3.13-7-7-7z" />
      <path className="cast-arc cast-arc-3" d="M1 10v2c4.97 0 9 4.03 9 9h2c0-6.08-4.93-11-11-11z" />
      {connected && <path d="M19 7H5v1.63c3.96 1.28 7.09 4.41 8.37 8.37H19V7z" />}
    </svg>
  )
}
