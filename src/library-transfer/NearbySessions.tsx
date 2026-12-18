import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useTranslation } from 'react-i18next'
import {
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

export function NearbySessions({ interfaceId, mode, disabled, onSelect, onSelectionPending }: {
  interfaceId: string;
  mode: TransferConnectionMode;
  disabled: boolean;
  onSelect: (address: string, name: string) => void;
  onSelectionPending?: (pending: boolean) => void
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
  const watching = snapshot?.state === 'starting' || snapshot?.state === 'searching'
    || (snapshot?.state === 'finished' && snapshot.peers.length > 0)
  useEffect(() => {
    if (id === undefined || !watching) {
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
  }, [id, watching])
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
  const state = pending === 'browse' ? 'starting' : failed ? 'unavailable' : snapshot?.state
  const hasPeers = Boolean(snapshot?.peers.length && !failed && pending !== 'browse')
  const empty = state === 'finished' && !hasPeers
  const searching = state === 'starting' || state === 'searching'
  return <section className="library-transfer-nearby" aria-label={t('libraryTransfer.nearby.title')}>
    {state && <p role={['denied', 'limited', 'unavailable'].includes(state) ? 'alert' : 'status'} aria-live="polite"
      className={searching ? 'library-transfer-nearby-searching' : state === 'finished' && hasPeers ? 'library-transfer-sr-only' : undefined}>
      {searching && <span className="spinner" aria-hidden="true" />}
      {t(empty ? 'libraryTransfer.nearby.empty' : `libraryTransfer.nearby.${state}`)}
    </p>}
    {snapshot && hasPeers && <>
      <h4>{t('libraryTransfer.nearby.title')}</h4>
      <p>{t('libraryTransfer.nearby.help')}</p>
      <ul>{snapshot.peers.map(peer => <li key={peer.id}>
        <button type="button" className="app-dialog-cancel library-transfer-peer" disabled={disabled || pending !== null} onClick={() => {
          void choose(peer.id)
        }}><bdi>{peer.name}</bdi><ChevronIcon direction="end" /></button>
      </li>)}</ul>
    </>}
    <button type="button" ref={searchButton} className={hasPeers || searching ? 'app-dialog-cancel' : 'app-dialog-submit library-transfer-primary'}
      disabled={disabled || pending !== null || !interfaceId} aria-busy={pending !== null || undefined} onClick={() => {
        void browse()
      }}>
      {snapshot || failed ? <RetryIcon /> : <SearchIcon />}
      {t(snapshot || failed ? 'libraryTransfer.nearby.refresh' : 'libraryTransfer.nearby.find')}
    </button>
  </section>
}
