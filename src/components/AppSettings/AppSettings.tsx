import {
  Fragment,
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import {
  ConceptualIcon,
  ModelsIcon,
} from '../icons'
import { ChevronIcon } from '../ChevronIcon/ChevronIcon'
import { useTranslation } from 'react-i18next'
import { getVersion } from '@tauri-apps/api/app'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { AppResetDialog } from '../../app-reset/AppResetDialog'
import type { AppResetBlocker } from '../../app-reset/appReset'
import type { ThemeChoice } from '../../hooks/useTheme'
import {
  APP_LOCALE_OPTIONS,
  changeAppLocale,
  currentAppLocale,
} from '../../i18n'
import { LibraryTransferDialog } from '../../library-transfer/LibraryTransferDialog'
import { openExternalUrl } from '../../utils/openExternalUrl'
import { isMobileUserAgent } from '../../utils/platform'
import { AppDialog } from '../AppDialog/AppDialog'
import { AppSelect } from '../AppSelect/AppSelect'
import { SettingsIcon } from '../SettingsIcon/SettingsIcon'
import { TrashIcon } from '../TrashIcon/TrashIcon'
import { SearchModelSetup } from './SearchModelSetup'
import { SearchActivity } from '../../search-semantic/SearchActivity'
import { semanticSearchStatus } from '../../search-semantic/semanticSearchStatus'
import type {
  ModelSelection,
  SemanticSearchController,
} from '../../search-semantic/useSemanticSearch'
import aiAudioUseNotice from '../../../AI_AUDIO_USE_NOTICE.md?raw'
import papercutLicense from '../../../LICENSE.md?raw'
import thirdPartyNotices from '../../../THIRD_PARTY_NOTICES.md?raw'
import './AppSettings.css'

const ZOOM_STORAGE_KEY = 'papercut.zoom.v1'
const DEFAULT_ZOOM = 100
const MIN_ZOOM = 70
const MAX_ZOOM = 200
const ZOOM_STEP = 10
const NEXT_THEME: Record<ThemeChoice, ThemeChoice> = {
  system: 'light',
  light: 'dark',
  dark: 'system',
}

type LegalNoticeId = 'ai-audio' | 'papercut' | 'third-party'

const LEGAL_NOTICE_CONTENT: Record<LegalNoticeId, string> = {
  'ai-audio': aiAudioUseNotice,
  papercut: papercutLicense,
  'third-party': thirdPartyNotices,
}

interface AppSettingsProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  onManageModels?: (origin?: 'search' | 'settings', format?: ModelSelection) => void
  themeChoice: ThemeChoice
  onThemeChange: (choice: ThemeChoice) => void
  developerMode: boolean
  onDeveloperModeChange: (enabled: boolean) => void
  onLibraryImported: () => void | Promise<void>
  semanticSearch: SemanticSearchController
  focusFormat?: ModelSelection
  searchOpen: boolean
  onSearchOpenChange: (open: boolean) => void
  eraseBlockedBy: AppResetBlocker | null
}

export function AppSettings({
  open,
  onOpenChange: setOpen,
  onManageModels,
  themeChoice,
  onThemeChange,
  developerMode,
  onDeveloperModeChange,
  onLibraryImported,
  semanticSearch,
  focusFormat,
  searchOpen,
  onSearchOpenChange: setSearchOpen,
  eraseBlockedBy,
}: AppSettingsProps) {
  const { t } = useTranslation()
  const tauriRuntime = isTauri()
  const [legalNoticesOpen, setLegalNoticesOpen] = useState(false)
  const [selectedLegalNotice, setSelectedLegalNotice] = useState<LegalNoticeId | null>(null)
  const [transferOpen, setTransferOpen] = useState(false)
  const [eraseOpen, setEraseOpen] = useState(false)
  const [version, setVersion] = useState<string | null>(() => tauriRuntime ? null : '')
  const settingsButton = useRef<HTMLButtonElement>(null)
  const manageModelsButton = useRef<HTMLButtonElement>(null)
  const returningFromModels = useRef(false)
  const transferButton = useRef<HTMLButtonElement>(null)
  const returningFromTransfer = useRef(false)
  const zoom = useAppZoom()
  useEffect(() => {
    if (open && returningFromModels.current && manageModelsButton.current) {
      returningFromModels.current = false
      manageModelsButton.current.focus()
    }
    if (open && returningFromTransfer.current && transferButton.current) {
      returningFromTransfer.current = false
      transferButton.current.focus()
    }
  }, [open])
  const closeSettings = useCallback(() => {
    setOpen(false)
    setSearchOpen(false)
    setLegalNoticesOpen(false)
    setSelectedLegalNotice(null)
    setEraseOpen(false)
  }, [setOpen, setSearchOpen])
  const themeOption = {
    system: t('settings.themeSystem'),
    light: t('settings.themeLight'),
    dark: t('settings.themeDark'),
  }[themeChoice]

  useEffect(() => {
    if (!tauriRuntime || !open || version !== null) {
      return
    }
    void getVersion()
      .then(setVersion)
      .catch(() => setVersion(''))
  }, [open, tauriRuntime, version])

  const versionLabel = version === null
    ? t('settings.versionLoading')
    : version || (tauriRuntime ? t('settings.versionUnavailable') : t('settings.webBuild'))
  const legalNotices = [
    {
      id: 'ai-audio' as const,
      title: t('settings.aiAudioUseNotice'),
    },
    {
      id: 'papercut' as const,
      title: t('settings.papercutLicense'),
    },
    {
      id: 'third-party' as const,
      title: t('settings.thirdPartyNotices'),
    },
  ]
  const selectedNotice = legalNotices.find(({ id }) => id === selectedLegalNotice)

  function openSearchDownloads(format?: ModelSelection) {
    setSearchOpen(false)
    setOpen(false)
    onManageModels?.('search', format)
  }

  return (
    <div className="app-settings">
      {tauriRuntime && <SearchActivity semantic={semanticSearch} onManage={() => {
        if (onManageModels && (semanticSearch.provider?.downloadingFormat || (!semanticSearch.busy && semanticSearch.activityNotice === 'downloadFailed'))) {
          openSearchDownloads()
          return
        }
        setOpen(true)
        setSearchOpen(true)
        setLegalNoticesOpen(false)
      }} />}

      <button
        type="button"
        className="app-settings-btn"
        ref={settingsButton}
        aria-label={t('settings.button')}
        aria-haspopup="dialog"
        title={t('settings.button')}
        onClick={() => {
          returningFromModels.current = false
          setOpen(true)
        }}
      >
        <SettingsIcon className="app-settings-icon" />
      </button>

      {searchOpen && (
        <AppDialog key="search" fallbackFocusRef={settingsButton} className="app-settings-search-dialog" title={t('settings.semantic.title')}
          showCloseButton onCancel={closeSettings} onBack={() => {
            setOpen(true)
            setSearchOpen(false)
          }}>
          <SearchModelSetup semantic={semanticSearch} focusFormat={focusFormat} onManageModels={onManageModels && openSearchDownloads} />
        </AppDialog>
      )}

      {open && !searchOpen && legalNoticesOpen && (
        <AppDialog
          key={selectedLegalNotice ?? 'legal-notices'}
          className="app-settings-legal-dialog"
          title={selectedNotice?.title ?? t('settings.privacyAndLegal')}
          showCloseButton
          onCancel={closeSettings}
          onBack={() => {
            if (selectedLegalNotice) {
              setSelectedLegalNotice(null)
            } else {
              setLegalNoticesOpen(false)
            }
          }}
        >
          {selectedLegalNotice ? (
            <LegalNoticeContent source={LEGAL_NOTICE_CONTENT[selectedLegalNotice]} />
          ) : (
            <nav className="app-settings-legal-notices" aria-label={t('settings.privacyAndLegal')}>
              <a
                className="app-settings-legal-notice-link"
                href="https://trypapercut.app/privacy/"
                target="_blank"
                rel="noopener noreferrer"
                onClick={(event) => {
                  if (tauriRuntime) {
                    event.preventDefault()
                    void openExternalUrl(event.currentTarget.href)
                  }
                }}
              >
                <span>{t('settings.privacyPolicy')}</span>
                <ChevronIcon direction="end" />
              </a>
              {legalNotices.map((notice) => (
                <button
                  key={notice.id}
                  type="button"
                  className="app-settings-legal-notice-link"
                  onClick={() => setSelectedLegalNotice(notice.id)}
                >
                  <span>{notice.title}</span>
                  <ChevronIcon direction="end" />
                </button>
              ))}
            </nav>
          )}
        </AppDialog>
      )}

      {open && !searchOpen && eraseOpen && (
        <AppResetDialog
          blockedBy={eraseBlockedBy}
          fallbackFocusRef={settingsButton}
          onBack={() => setEraseOpen(false)}
          onClose={closeSettings}
          onExportFirst={() => {
            setOpen(false)
            setTransferOpen(true)
          }}
        />
      )}

      {open && !searchOpen && !legalNoticesOpen && !eraseOpen && (
        <AppDialog
          key="general" className="app-settings-dialog" fallbackFocusRef={settingsButton} title={t('settings.title')}
          showCloseButton
          onCancel={closeSettings}
        >
          <section className="app-settings-section" aria-labelledby="app-settings-preferences">
            <h3 id="app-settings-preferences">{t('settings.preferences')}</h3>

            <div className="app-setting">
              <span id="app-setting-language">{t('settings.language')}</span>
              <AppSelect
                className="app-setting-select"
                value={currentAppLocale()}
                options={APP_LOCALE_OPTIONS.map((option) => ({
                  value: option.value,
                  label: option.experimental
                    ? `${option.label} (${t('settings.experimental')})`
                    : option.label,
                }))}
                ariaLabelledBy="app-setting-language"
                onChange={(locale) => {
                  void changeAppLocale(locale)
                }}
              />
            </div>

            <div className="app-setting">
              <span id="app-setting-theme">{t('settings.theme')}</span>
              <button
                type="button"
                className="app-theme-cycle"
                aria-labelledby="app-setting-theme app-setting-theme-value"
                onClick={() => onThemeChange(NEXT_THEME[themeChoice])}
              >
                <ThemeIcon choice={themeChoice} />
                <span id="app-setting-theme-value">{themeOption}</span>
              </button>
            </div>

            {zoom.supported && (
              <div className="app-setting">
                <span id="app-setting-zoom">{t('settings.zoom')}</span>
                <div className="app-setting-control">
                  <div className="app-zoom-control" role="group" aria-labelledby="app-setting-zoom">
                    <button
                      type="button"
                      aria-label={t('settings.zoomDecrease')}
                      title={t('settings.zoomDecrease')}
                      disabled={zoom.value <= MIN_ZOOM}
                      onClick={() => zoom.setValue(zoom.value - ZOOM_STEP)}
                    >
                      &minus;
                    </button>
                    <output aria-live="polite">{zoom.value}%</output>
                    <button
                      type="button"
                      aria-label={t('settings.zoomIncrease')}
                      title={t('settings.zoomIncrease')}
                      disabled={zoom.value >= MAX_ZOOM}
                      onClick={() => zoom.setValue(zoom.value + ZOOM_STEP)}
                    >
                      +
                    </button>
                  </div>
                  {zoom.value !== DEFAULT_ZOOM && (
                    <button className="app-zoom-reset" type="button" onClick={() => zoom.setValue(DEFAULT_ZOOM)}>
                      {t('settings.zoomReset')}
                    </button>
                  )}
                </div>
              </div>
            )}
            {onManageModels && (
              <button
                ref={manageModelsButton}
                type="button"
                className="app-settings-data-action app-settings-row"
                onClick={() => {
                  returningFromModels.current = true
                  setOpen(false)
                  onManageModels()
                }}
              >
                <span className="app-settings-row-label"><ModelsIcon className="app-settings-data-icon" />{t('common.manageModels')}</span>
                <ChevronIcon direction="end" />
              </button>
            )}
          </section>

          {tauriRuntime && (
            <section className="app-settings-section app-settings-search" aria-labelledby="app-settings-search">
              <h3 id="app-settings-search">{t('settings.search')}</h3>
              <button
                type="button"
                className="app-settings-data-action app-settings-row app-settings-search-action"
                aria-labelledby="app-settings-search-title"
                aria-describedby="app-settings-search-status"
                onClick={() => setSearchOpen(true)}
              >
                <span className="app-settings-row-copy">
                  <span id="app-settings-search-title" className="app-settings-row-label"><ConceptualIcon className="app-settings-data-icon" />{t('settings.semantic.title')}</span>
                  <span id="app-settings-search-status" className="app-settings-search-summary">
                    {t(`settings.semantic.summary.${semanticSearchStatus(semanticSearch)}`)}
                  </span>
                </span>
                <ChevronIcon direction="end" />
              </button>
            </section>
          )}

          {tauriRuntime && (
            <section className="app-settings-section app-settings-data" aria-labelledby="app-settings-data">
              <h3 id="app-settings-data">{t('settings.data')}</h3>
              <button
                type="button"
                ref={transferButton}
                className="app-settings-data-action app-settings-row"
                onClick={() => {
                  setOpen(false)
                  setTransferOpen(true)
                }}
              >
                <span className="app-settings-row-label"><TransferIcon />{t('settings.transferLibrary')}</span>
                <ChevronIcon direction="end" />
              </button>
              <button
                type="button"
                className="app-settings-data-action app-settings-row app-settings-erase-action"
                onClick={() => setEraseOpen(true)}
              >
                <span className="app-settings-row-label">
                  <TrashIcon className="app-settings-data-icon" />
                  {t('settings.erase.open')}
                </span>
                <ChevronIcon direction="end" />
              </button>
            </section>
          )}

          <div className="app-settings-developer">
            <label className="app-setting app-setting-toggle">
              <span>{t('settings.developerMode')}</span>
              <span className="app-switch">
                <input
                  type="checkbox"
                  checked={developerMode}
                  onChange={(event) => onDeveloperModeChange(event.target.checked)}
                />
                <span aria-hidden="true" />
              </span>
            </label>
          </div>

          <section className="app-settings-section app-settings-about" aria-labelledby="app-settings-about">
            <h3 id="app-settings-about">{t('settings.about')}</h3>
            <button
              type="button"
              className="app-settings-data-action app-settings-row"
              onClick={() => setLegalNoticesOpen(true)}
            >
              <span>{t('settings.privacyAndLegal')}</span>
              <ChevronIcon direction="end" />
            </button>
            <div className="app-settings-version">
              <span>{t('settings.version')}</span>
              <strong>{versionLabel}</strong>
            </div>
          </section>
        </AppDialog>
      )}

      {transferOpen && (
        <LibraryTransferDialog
          fallbackFocusRef={settingsButton}
          onClose={() => {
            setTransferOpen(false)
            closeSettings()
          }}
          onBack={() => {
            returningFromTransfer.current = true
            setTransferOpen(false)
            setOpen(true)
          }}
          onImported={onLibraryImported}
        />
      )}
    </div>
  )
}

function ThemeIcon({ choice }: { choice: ThemeChoice }) {
  if (choice === 'system') {
    return (
      <svg className="app-theme-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
        <rect x="3" y="4" width="18" height="14" rx="2" />
        <path d="M8 22h8M12 18v4" />
      </svg>
    )
  }
  if (choice === 'light') {
    return (
      <svg className="app-theme-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
        <circle cx="12" cy="12" r="4" />
        <path d="M12 2v2M12 20v2M4.93 4.93l1.42 1.42M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.42-1.42M17.66 6.34l1.41-1.41" />
      </svg>
    )
  }
  return (
    <svg className="app-theme-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M21 12.8A9 9 0 1 1 11.2 3 7 7 0 0 0 21 12.8Z" />
    </svg>
  )
}

function TransferIcon() {
  return (
    <svg className="app-settings-data-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <path d="M7 7h13m0 0-3-3m3 3-3 3M17 17H4m0 0 3 3m-3-3 3-3" />
    </svg>
  )
}

function LegalNoticeContent({ source }: { source: string }) {
  const blocks = source.trim().split(/\n\s*\n/).slice(1)

  return (
    <div className="app-settings-legal-content" dir="ltr">
      {blocks.map((block, index) => {
        const heading = block.match(/^##\s+(.+)$/)
        if (heading) {
          return <h3 key={index}>{renderLegalInline(heading[1])}</h3>
        }

        return <p key={index}>{renderLegalInline(block.replace(/\s*\n\s*/g, ' '))}</p>
      })}
    </div>
  )
}

function renderLegalInline(text: string): ReactNode[] {
  return text
    .split(/(\*\*[^*]+\*\*|`[^`]+`|_[^_]+_|https?:\/\/\S+)/g)
    .filter(Boolean)
    .map((part, index) => {
      if (part.startsWith('**') && part.endsWith('**')) {
        return <strong key={index}>{part.slice(2, -2)}</strong>
      }
      if (part.startsWith('`') && part.endsWith('`')) {
        return <code key={index}>{part.slice(1, -1)}</code>
      }
      if (part.startsWith('_') && part.endsWith('_')) {
        return <em key={index}>{part.slice(1, -1)}</em>
      }
      if (part.startsWith('http://') || part.startsWith('https://')) {
        return (
          <button
            key={index}
            type="button"
            className="app-settings-legal-link"
            onClick={() => {
              void openExternalUrl(part)
            }}
          >
            {part}
          </button>
        )
      }
      return <Fragment key={index}>{part}</Fragment>
    })
}

function useAppZoom() {
  const supported = isTauri() && !isMobileUserAgent()
  const [value, setValueState] = useState(() => loadZoom())
  const setZoom = useCallback((next: number) => {
    const clamped = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, next))
    setValueState(clamped)
    saveZoom(clamped)
  }, [])

  // Tauri applies WebView zoom outside the DOM, so restore it explicitly on
  // startup and after every preference change.
  useEffect(() => {
    if (!supported) {
      return
    }
    void getCurrentWebview().setZoom(value / 100).catch(() => {})
  }, [supported, value])

  useEffect(() => {
    if (!supported) {
      return
    }

    function handleKeyDown(event: KeyboardEvent) {
      if (!event.ctrlKey && !event.metaKey) {
        return
      }
      if (event.key === '0') {
        event.preventDefault()
        setZoom(DEFAULT_ZOOM)
      } else if (event.key === '+' || event.key === '=') {
        event.preventDefault()
        setZoom(value + ZOOM_STEP)
      } else if (event.key === '-') {
        event.preventDefault()
        setZoom(value - ZOOM_STEP)
      }
    }

    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [setZoom, supported, value])

  return {
    supported,
    value,
    setValue: setZoom,
  }
}

function loadZoom(): number {
  try {
    const value = Number(window.localStorage.getItem(ZOOM_STORAGE_KEY))
    return Number.isFinite(value) && value >= MIN_ZOOM && value <= MAX_ZOOM
      ? value
      : DEFAULT_ZOOM
  } catch {
    return DEFAULT_ZOOM
  }
}

function saveZoom(value: number): void {
  try {
    window.localStorage.setItem(ZOOM_STORAGE_KEY, String(value))
  } catch {
    // Zoom still works when preference persistence is unavailable.
  }
}
