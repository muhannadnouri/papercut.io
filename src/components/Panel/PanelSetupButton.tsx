import type { ReactNode } from 'react'
import { SettingsIcon } from '../SettingsIcon/SettingsIcon'
import './Panel.css'

export function PanelSetupButton({ title, summary, disabled, onClick }: {
  title: string
  summary: ReactNode
  disabled?: boolean
  onClick: () => void
}) {
  return (
    <button type="button" className="panel-setup-button" aria-haspopup="dialog" disabled={disabled} onClick={onClick}>
      <span className="panel-setup-button-icon" aria-hidden="true"><SettingsIcon /></span>
      <span className="panel-setup-button-main">
        <strong className="panel-setup-button-title">{title}</strong>
        <small className="panel-setup-button-summary" dir="auto">{summary}</small>
      </span>
    </button>
  )
}
