import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import papercutIcon from '../../assets/papercut-icon.png'
import './AppHeader.css'

interface AppHeaderProps {
  actions?: ReactNode
}

export function AppHeader({ actions }: AppHeaderProps) {
  const { t } = useTranslation()

  const capabilities = [
    t('app.capabilities.search'),
    t('app.capabilities.read'),
    t('app.capabilities.translate'),
    t('app.capabilities.listen'),
  ]

  return (
    <header className="app-header">
      <div className="app-header-actions">
        {actions}
      </div>
      <div className="app-title-container">
        <h1 className="app-title">
          <img className="app-title-icon" src={papercutIcon} alt="" aria-hidden="true" />
          <span>Papercut</span>
        </h1>
      </div>
      <p className="app-subtitle">
        {capabilities.map((word, index) => (
          <span key={word}>
            {index > 0 && <span aria-hidden="true"> · </span>}
            {word}
          </span>
        ))}
      </p>
      <p className="app-offline">{t('app.offline')}</p>
    </header>
  )
}
