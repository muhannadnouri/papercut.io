import type {
  ReactNode,
  Ref,
} from 'react'
import {
  Button,
  Menu,
  MenuTrigger,
  Popover,
} from 'react-aria-components'
import { MoreActionsIcon } from '../icons'
import './SavedItemActions.css'

export function SavedItemActions({
  label,
  open,
  disabled,
  onOpenChange,
  triggerRef,
  note,
  children,
}: {
  label: string
  open: boolean
  disabled?: boolean
  onOpenChange: (open: boolean) => void
  triggerRef?: Ref<HTMLButtonElement>
  note?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="saved-item-actions-menu">
      <MenuTrigger isOpen={open} onOpenChange={onOpenChange}>
        <Button ref={triggerRef} className="saved-item-actions-trigger" isDisabled={disabled} aria-label={label}>
          <MoreActionsIcon className="saved-item-actions-icon" />
        </Button>
        <Popover className="saved-item-actions-popover" placement="bottom end" offset={6} containerPadding={8} shouldFlip>
          <div className="saved-item-actions-surface">
            <Menu className="saved-item-actions-options" aria-label={label}>{children}</Menu>
            {note && <div className="saved-item-actions-note">{note}</div>}
          </div>
        </Popover>
      </MenuTrigger>
    </div>
  )
}
