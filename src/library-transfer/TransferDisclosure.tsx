import {
  useId,
  useState,
  type ReactNode,
} from 'react'
import { ChevronIcon } from '../components/ChevronIcon/ChevronIcon'

export function TransferDisclosure({ title, children, className, openForRecovery = false }: {
  title: string
  children: ReactNode
  className?: string
  openForRecovery?: boolean
}) {
  const panelId = useId()
  const [open, setOpen] = useState(openForRecovery)
  const [previousRecovery, setPreviousRecovery] = useState(openForRecovery)
  if (previousRecovery !== openForRecovery) {
    setPreviousRecovery(openForRecovery)
    if (openForRecovery) {
      setOpen(true)
    }
  }

  // Native WebKitGTK exposes HTML summary without an actionable disclosure role or state.
  return <div className={className}>
    <button type="button" className="setup-advanced-summary library-transfer-disclosure-trigger" aria-expanded={open}
      aria-controls={panelId} onClick={() => setOpen(value => !value)}>
      <ChevronIcon direction="end" />{title}
    </button>
    <div id={panelId} hidden={!open}>{children}</div>
  </div>
}
