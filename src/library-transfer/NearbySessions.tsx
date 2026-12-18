import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import {
  PairingCodeIcon,
  RetryIcon,
  SearchIcon,
} from '../components/icons'
import { ChevronIcon } from '../components/ChevronIcon/ChevronIcon'
import {
  getTransferDiscovery,
  selectTransferPeer,
  startTransferDiscovery,
  stopTransferDiscovery,
  type TransferConnectionMode,
  type TransferDiscoverySnapshot,
} from './libraryTransfer'

export function NearbySessions({ interfaceId, mode, disabled, onSelect, onSelectionPending, onManual }: {
  interfaceId: string;
  mode: TransferConnectionMode;
  disabled: boolean;
  onSelect: (address: string, name: string) => void;
  onSelectionPending?: (pending: boolean) => void;
  onManual?: () => void
}) {
  const { t } = useTranslation()
  const [snapshot, setSnapshot] = useState<TransferDiscoverySnapshot | null>(null)
  const [pending, setPending] = useState<'browse' | 'select' | null>(null)
  const [failed, setFailed] = useState(false)
  const session = useRef<number | null>(null)
  const alive = useRef(true)
  const generation = useRef(0)
  const searchButton = useRef<HTMLButtonElement>(null)
  useLayoutEffect(() => {
    if (failed && !pending && !disabled && document.activeElement === document.body) {
      searchButton.current?.focus()
    }
  }, [failed, pending, disabled])
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
      onSelectionPending?.(false)
      if (session.current !== null) {
        void stopTransferDiscovery(session.current).catch(() => {})
      }
    }
  }, [onSelectionPending])
  const id = snapshot?.id
  const isDiscovering = snapshot?.state === 'starting' || snapshot?.state === 'searching'
  const hasResultsToRefresh = snapshot?.state === 'finished' && snapshot.peers.length > 0
  const shouldPollDiscovery = isDiscovering || hasResultsToRefresh
  useEffect(() => {
    if (id === undefined || !shouldPollDiscovery) {
      return
    }
    const attempt = generation.current
    let disposed = false
    let polling = false
    const timer = window.setInterval(() => {
      if (polling) {
        return
      }
      polling = true
      void getTransferDiscovery(id).then(next => {
        if (!disposed && generation.current === attempt) {
          setSnapshot(next)
          setFailed(!next)
        }
      }).catch(() => {
        if (!disposed && generation.current === attempt) {
          setFailed(true)
        }
      }).finally(() => {
        polling = false
      })
    }, 250)
    return () => {
      disposed = true
      window.clearInterval(timer)
    }
  }, [id, shouldPollDiscovery])
  async function browse() {
    if (disabled || pending) {
      return
    }
    generation.current += 1
    setPending('browse')
    setFailed(false)
    try {
      const next = await startTransferDiscovery(interfaceId, mode)
      if (!alive.current) {
        await stopTransferDiscovery(next.id)
        return
      }
      session.current = next.id
      setSnapshot(next)
    } catch {
      if (alive.current) {
        setFailed(true)
      }
    } finally {
      if (alive.current) {
        setPending(null)
      }
    }
  }
  async function choose(peer: string) {
    if (!snapshot || disabled || pending) {
      return
    }
    setPending('select')
    setFailed(false)
    onSelectionPending?.(true)
    const name = snapshot.peers.find(candidate => candidate.id === peer)?.name ?? ''
    try {
      const address = await selectTransferPeer(snapshot.id, peer)
      if (alive.current) {
        onSelect(address, name)
      }
    } catch {
      if (alive.current) {
        setFailed(true)
      }
    } finally {
      if (alive.current) {
        setPending(null)
        onSelectionPending?.(false)
      }
    }
  }
  const startingSearch = pending === 'browse'
  const checkingPeer = pending === 'select'
  const discoveryState = startingSearch ? 'starting' : failed ? 'unavailable' : snapshot?.state
  const peers = failed || startingSearch ? [] : snapshot?.peers ?? []
  const searchFinished = discoveryState === 'finished'
  const hasResults = peers.length > 0
  const emptySearch = searchFinished && !hasResults
  const searching = discoveryState === 'starting' || discoveryState === 'searching'
  const blockedDiscovery = discoveryState === 'denied' || discoveryState === 'unsupported'
    || discoveryState === 'unavailable' || discoveryState === 'limited'
  const showManualFirst = Boolean(onManual && blockedDiscovery)
  const showSearchAsSecondary = hasResults || searching || showManualFirst
  const repeatSearch = Boolean(snapshot || failed)
  const actionsDisabled = disabled || pending !== null
  const manualAction = onManual && <button key="manual" type="button" className={showManualFirst
    ? 'app-dialog-submit library-transfer-primary' : 'library-transfer-secondary-action'}
  disabled={disabled || checkingPeer} onClick={onManual}>
    <PairingCodeIcon />{t('libraryTransfer.manualAddress')}
  </button>
  const searchAction = <button key="search" type="button" ref={searchButton} className={showSearchAsSecondary
    ? 'library-transfer-secondary-action' : 'app-dialog-submit library-transfer-primary'}
  disabled={actionsDisabled || !interfaceId} aria-busy={pending !== null || undefined} onClick={() => {
    void browse()
  }}>
    {repeatSearch ? <RetryIcon /> : <SearchIcon />}
    {t(repeatSearch ? 'libraryTransfer.nearby.refresh' : 'libraryTransfer.nearby.find')}
  </button>
  return <section className="library-transfer-nearby" aria-label={t('libraryTransfer.nearby.title')}>
    {discoveryState && <p role={blockedDiscovery ? 'alert' : 'status'} aria-live="polite"
      className={searching ? 'library-transfer-nearby-searching' : searchFinished && hasResults ? 'library-transfer-sr-only' : undefined}>
      {searching && <span className="spinner" aria-hidden="true" />}
      {t(emptySearch ? 'libraryTransfer.nearby.empty' : `libraryTransfer.nearby.${discoveryState}`)}
    </p>}
    {hasResults && <>
      <h4>{t('libraryTransfer.nearby.title')}</h4>
      <p>{t('libraryTransfer.nearby.help')}</p>
      <ul>{peers.map(peer => <li key={peer.id}>
        <button type="button" className="app-dialog-cancel library-transfer-peer" disabled={actionsDisabled} onClick={() => {
          void choose(peer.id)
        }}><bdi>{peer.name}</bdi><ChevronIcon direction="end" /></button>
      </li>)}</ul>
    </>}
    {showManualFirst ? [manualAction, searchAction] : [searchAction, manualAction]}
  </section>
}
