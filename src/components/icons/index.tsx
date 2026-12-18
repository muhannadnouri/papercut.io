import { TrashIcon } from '../TrashIcon/TrashIcon'

type IconProps = { className?: string }

export function InfoIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="12" cy="12" r="9" /><path d="M12 11v6m0-10v1" />
    </svg>
  )
}

export function EditIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16v4Z" />
      <path d="m13.5 6.5 4 4" />
    </svg>
  )
}

export function SearchIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="11" cy="11" r="7" />
      <path d="m16 16 5 5" />
    </svg>
  )
}

export function ConceptualIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="5" cy="12" r="3" />
      <circle cx="18" cy="5" r="3" />
      <circle cx="18" cy="19" r="3" />
      <path d="m8 10.5 7-4m-7 7 7 4" />
    </svg>
  )
}

export function OutlineIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M9 6h11M9 12h11M9 18h11" />
      <circle cx="4" cy="6" r="1" />
      <circle cx="4" cy="12" r="1" />
      <circle cx="4" cy="18" r="1" />
    </svg>
  )
}

export function ExportIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5" />
    </svg>
  )
}

/** Transfer a file into the library. */
export function ImportIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M12 15V3m-5 5 5-5 5 5M4 16v5h16v-5" />
    </svg>
  )
}

export function DevicesIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M12 16H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2M8 16v4m-3 0h7" />
      <rect x="15" y="9" width="7" height="12" rx="1.5" />
    </svg>
  )
}

export function SendIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="m3 11 18-8-8 18-3-7-7-3Zm7 3 5-5" />
    </svg>
  )
}

export function ReceiveIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <rect x="5" y="9" width="14" height="12" rx="2" />
      <path d="M12 2v12m-4-4 4 4 4-4" />
    </svg>
  )
}

export function PairingCodeIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="8" cy="8" r="5" />
      <path d="m12 12 9 9m-3-3 2-2m-5-1 2-2" />
    </svg>
  )
}

export function RetryIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M4 10a8 8 0 1 1 1 7M4 4v6h6" />
    </svg>
  )
}

export function BookIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M12 6C9 4 5 4 2 5v14c3-1 7-1 10 1 3-2 7-2 10-1V5c-3-1-7-1-10 1Zm0 0v14" />
    </svg>
  )
}

export function DocumentIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M5 3h9l5 5v13H5Zm9 0v6h5M8 13h8M8 17h6" />
    </svg>
  )
}

export function MoreActionsIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <circle cx="12" cy="5" r="2" />
      <circle cx="12" cy="12" r="2" />
      <circle cx="12" cy="19" r="2" />
    </svg>
  )
}

export function MoveToFolderIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M3 10V5h6l3 3h9v12H3v-1M2 14h12m-4-4 4 4-4 4" />
    </svg>
  )
}

export function FolderIcon({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path d="M2 4h4l2 2h6v7H2Z" />
    </svg>
  )
}

export function HeadphonesIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M4 14v-2a8 8 0 0 1 16 0v2M4 14h4v7H6a2 2 0 0 1-2-2zm16 0h-4v7h2a2 2 0 0 0 2-2z" />
    </svg>
  )
}

export function ModelsIcon({ className }: IconProps) {
  return <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    <path d="m12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5" />
  </svg>
}

export function ModelActionIcon({ action }: { action: 'download' | 'remove' | 'verify' | 'cancel' | 'retry' | 'busy' }) {
  if (action === 'busy') {
    return <span className="spinner model-action-icon" aria-hidden="true" />
  }
  if (action === 'download') {
    return <ExportIcon className="model-action-icon" />
  }
  if (action === 'retry') {
    return <RetryIcon className="model-action-icon" />
  }
  if (action === 'remove') {
    return <TrashIcon className="model-action-icon" />
  }
  return <svg className="model-action-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    <path d={action === 'verify' ? 'm4 12 5 5L20 6' : 'm6 6 12 12M18 6 6 18'} />
  </svg>
}

/** X mark for cancel, dismiss and close actions. */
export function CloseIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="m6 6 12 12M18 6 6 18" />
    </svg>
  )
}

/** Rounded square for "stop" actions (media stop symbol). */
export function StopIcon({ className }: IconProps) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <rect x="6" y="6" width="12" height="12" rx="2" />
    </svg>
  )
}
