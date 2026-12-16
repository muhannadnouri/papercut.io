import {
  useId,
  type ReactNode,
} from 'react'
import { useTranslation } from 'react-i18next'
import { ModelsIcon } from '../icons'

export function ModelSetupStatus({ status, installed, id }: { status: string; installed?: boolean; id?: string }) {
  return (
    <span className={'model-setup-state' + (installed ? ' model-setup-state-installed' : '')}
      id={id} role={id ? 'status' : undefined}>
      {installed && (
        <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">
          <path d="m4 12 5 5L20 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      )}
      {status}
    </span>
  )
}

export function ModelSetupField({
  className = '',
  value,
  label,
  title,
  status,
  statusId,
  installed,
  disabled,
  onChange,
  onManageModels,
  children,
}: {
  className?: string
  value: string
  label: string
  title?: string
  status: string
  statusId?: string
  installed?: boolean
  disabled?: boolean
  onChange: (id: string) => void
  onManageModels?: () => void
  children: ReactNode
}) {
  const { t } = useTranslation()
  const fieldId = useId()
  const generatedStatusId = useId()
  const descriptionId = statusId ?? generatedStatusId
  return (
    <div className={`model-setup-field ${className}`}>
      <div className="model-setup-field-heading">
        <label htmlFor={fieldId}><span aria-hidden="true">🤖 </span>{label}</label>
        <ModelSetupStatus status={status} installed={installed} id={descriptionId} />
      </div>
      <select id={fieldId} className="model-setup-select" value={value}
        onChange={event => onChange(event.target.value)} disabled={disabled} aria-describedby={descriptionId} title={title}>
        {children}
      </select>
      {onManageModels && (
        <button className="model-setup-button" type="button" aria-haspopup="dialog" onClick={onManageModels}>
          <ModelsIcon className="model-setup-manage-icon" />
          {t('common.manageModels')}
        </button>
      )}
    </div>
  )
}
