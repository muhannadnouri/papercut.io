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
  const visibleItems = filterTransferDocuments(items, filter.query, locale, [...selected], filter.selectedOnly)
  const selectableIds = visibleItems.filter(item => !requiredIds?.has(item.id)).map(item => item.id)
  const selectedInScopeCount = selectableIds.filter(id => selected.has(id)).length
  const allVisibleSelected = selectableIds.length > 0 && selectedInScopeCount === selectableIds.length
  const hasSearchQuery = Boolean(filter.query.trim())

  const hasActiveFilter = hasSearchQuery || filter.selectedOnly

  const clearFilter = (showAll: boolean) => {
    onFilterChange({
      query: '',
      selectedOnly: showAll ? false : filter.selectedOnly,
    })
    search.current?.focus()
  }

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
        disabled={disabled} onClick={() => clearFilter(false)}><CloseIcon /></button>}
    </div>
    <div className="library-transfer-picker-toolbar">
      {filter.selectedOnly ? <button type="button" className="library-transfer-picker-clear"
        disabled={disabled || !selectedInScopeCount} onClick={() => {
          selectedOnly.current?.focus()
          onSelectionChange(current => updateScopedSelection(current, selectableIds, false))
        }}>
        {t('libraryTransfer.deselectShownDocuments')}
      </button> : <label>
        <input type="checkbox" className="library-transfer-picker-master" checked={allVisibleSelected}
          ref={element => {
            if (element) {
              element.indeterminate = selectedInScopeCount > 0 && !allVisibleSelected
            }
          }} disabled={disabled || !selectableIds.length}
          onChange={event => {
            const checked = event.target.checked
            onSelectionChange(current => updateScopedSelection(current, selectableIds, checked))
          }} />
        <span>{t(hasSearchQuery ? 'libraryTransfer.selectMatchingDocuments' : 'libraryTransfer.selectAllShown', { count: selectableIds.length })}</span>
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
    {hasActiveFilter && <p className="library-transfer-picker-results" role="status">
      {t('libraryTransfer.pickerResults', {
        shown: visibleItems.length,
        count: items.length,
      })}
    </p>}
    <div className="library-transfer-picker-list" ref={list}>
      {visibleItems.map(item => {
        const required = requiredIds?.has(item.id)
        return <label key={item.id}>
          <input type="checkbox" checked={selected.has(item.id)} disabled={disabled || required}
            onChange={event => {
              const checked = event.target.checked
              const removingFocusedRow = !checked && filter.selectedOnly && event.target === document.activeElement
              if (removingFocusedRow) {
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
      {!visibleItems.length && <div className="library-transfer-empty">
        <p>{t(filter.selectedOnly ? 'libraryTransfer.noSelectedContent' : 'libraryTransfer.noMatchingContent')}</p>
        <button type="button" className="library-transfer-picker-clear" disabled={disabled} onClick={() => clearFilter(true)}>{t(filter.selectedOnly ? 'libraryTransfer.showAllItems' : 'libraryTransfer.clearSearch')}</button>
      </div>}
    </div>
  </div>
}
