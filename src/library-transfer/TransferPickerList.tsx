import {
  useEffect,
  useRef,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from 'react'
import { useTranslation } from 'react-i18next'
import {
  CloseIcon,
  SearchIcon,
} from '../components/icons'
import {
  filterTransferDocuments,
  updateScopedSelection,
} from './documentSelection'

export interface PickerFilter {
  query: string
  selectedOnly: boolean
}

interface PickerItem {
  id: string
  title: string
  originalFileName?: string | null
}

interface TransferPickerListProps<T> {
  items: T[]
  selectedIds: string[]
  requiredIds?: ReadonlySet<string>
  filter: PickerFilter
  onFilterChange: (filter: PickerFilter) => void
  onSelectionChange: Dispatch<SetStateAction<string[]>>
  locale: string
  disabled: boolean
  searchLabel: string
  emptyLabel: string
  renderMeta: (item: T) => ReactNode
}

export function TransferPickerList<T extends PickerItem>({
  items, selectedIds, requiredIds, filter, onFilterChange, onSelectionChange,
  locale, disabled, searchLabel, emptyLabel, renderMeta,
}: TransferPickerListProps<T>) {
  const { t } = useTranslation()
  const list = useRef<HTMLDivElement>(null)
  const search = useRef<HTMLInputElement>(null)
  const selectedOnly = useRef<HTMLInputElement>(null)
  const selected = new Set([...selectedIds, ...(requiredIds ?? [])])
  const visible = filterTransferDocuments(items, filter.query, locale, [...selected], filter.selectedOnly)
  const mutableIds = visible.filter(item => !requiredIds?.has(item.id)).map(item => item.id)
  const checkedCount = mutableIds.filter(id => selected.has(id)).length
  const allChecked = mutableIds.length > 0 && checkedCount === mutableIds.length
  const searching = Boolean(filter.query.trim())

  useEffect(() => {
    if (list.current) {
      list.current.scrollTop = 0
    }
  }, [filter.query, filter.selectedOnly])

  if (!items.length) {
    return <p className="library-transfer-empty">{emptyLabel}</p>
  }

  return <div className="library-transfer-picker">
    <div className="library-transfer-filter">
      <SearchIcon />
      <input type="search" ref={search} aria-label={searchLabel} placeholder={searchLabel}
        value={filter.query} disabled={disabled} onChange={event => onFilterChange({
          ...filter,
          query: event.target.value,
        })} />
      {filter.query && <button type="button" className="app-dialog-cancel" aria-label={t('libraryTransfer.clearSearch')}
        disabled={disabled} onClick={() => {
          onFilterChange({
            ...filter,
            query: '',
          })
          search.current?.focus()
        }}><CloseIcon /></button>}
    </div>
    <div className="library-transfer-picker-toolbar">
      {filter.selectedOnly ? <button type="button" className="library-transfer-picker-clear"
        disabled={disabled || !checkedCount} onClick={() => {
          selectedOnly.current?.focus()
          onSelectionChange(current => updateScopedSelection(current, mutableIds, false))
        }}>
        {t('libraryTransfer.deselectShownDocuments')}
      </button> : <label>
        <input type="checkbox" className="library-transfer-picker-master" checked={allChecked}
          ref={element => {
            if (element) {
              element.indeterminate = checkedCount > 0 && !allChecked
            }
          }} disabled={disabled || !mutableIds.length}
          onChange={event => {
            const checked = event.target.checked
            onSelectionChange(current => updateScopedSelection(current, mutableIds, checked))
          }} />
        <span>{t(searching ? 'libraryTransfer.selectMatchingDocuments' : 'common.selectAll')} ({mutableIds.length.toLocaleString(locale)})</span>
      </label>}
      <label>
        <input type="checkbox" ref={selectedOnly} checked={filter.selectedOnly} disabled={disabled}
          onChange={event => onFilterChange({
            ...filter,
            selectedOnly: event.target.checked,
          })} />
        <span>{t('libraryTransfer.showSelectedDocuments')}</span>
      </label>
    </div>
    {(searching || filter.selectedOnly) && <p className="library-transfer-picker-results" role="status">
      {t('libraryTransfer.pickerResults', {
        shown: visible.length,
        count: items.length,
      })}
    </p>}
    <div className="library-transfer-picker-list" ref={list}>
      {visible.map(item => {
        const required = requiredIds?.has(item.id)
        return <label key={item.id}>
          <input type="checkbox" checked={selected.has(item.id)} disabled={disabled || required}
            onChange={event => {
              const checked = event.target.checked
              if (!checked && filter.selectedOnly && event.target === document.activeElement) {
                selectedOnly.current?.focus()
              }
              onSelectionChange(current => updateScopedSelection(current, [item.id], checked))
            }} />
          <span>
            <strong><bdi>{item.title}</bdi></strong>
            <small className="library-transfer-item-meta">{renderMeta(item)}</small>
          </span>
        </label>
      })}
      {!visible.length && <p className="library-transfer-empty">
        {t(filter.selectedOnly ? 'libraryTransfer.noSelectedContent' : 'libraryTransfer.noMatchingContent')}
      </p>}
    </div>
  </div>
}
