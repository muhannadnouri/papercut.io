import {
  useMemo,
  useRef,
} from 'react'
import { useTranslation } from 'react-i18next'
import type { DocumentInfo } from '../../types/search'
import type {
  AuthorGroup,
  DocumentScopeMode,
} from '../../hooks/useDocumentFilters'
import type { UploadedLibraryOrganization } from '../../uploads/DocumentUploads'
import { BundledDocumentTree } from '../BundledDocumentTree/BundledDocumentTree'
import { Panel } from '../Panel/Panel'
import { DocumentList } from '../DocumentList/DocumentList'
import { UploadedLibraryTree } from '../UploadedLibraryTree/UploadedLibraryTree'
import { splitDocumentGroupsBySource } from '../DocumentBrowser/documentGroups'
import '../DocumentBrowser/DocumentBrowser.css'

interface SearchScopeProps {
  collapsedAuthors: Set<string>
  docFilterLower: string
  documentFilter: string
  filterTitleByUrl: Map<string, string>
  groupedDocs: AuthorGroup[]
  libraryOrganization?: UploadedLibraryOrganization
  selectedFilters: Set<string>
  scopeMode: DocumentScopeMode
  onClearFilters: () => void
  onScopeModeChange: (mode: DocumentScopeMode) => void
  onFilterChange: (value: string) => void
  onToggleAllInGroup: (docs: DocumentInfo[]) => void
  onToggleAuthor: (author: string) => void
  onToggleFilter: (url: string) => void
}

/**
 * Search-scope control for the Search tab: active-document chips plus a
 * collapsible selector to include or exclude documents from each query.
 */
export function SearchScope({
  collapsedAuthors,
  docFilterLower,
  documentFilter,
  filterTitleByUrl,
  groupedDocs,
  libraryOrganization,
  selectedFilters,
  scopeMode,
  onClearFilters,
  onScopeModeChange,
  onFilterChange,
  onToggleAllInGroup,
  onToggleAuthor,
  onToggleFilter,
}: SearchScopeProps) {
  const { t, i18n } = useTranslation()
  const scopeToggle = useRef<HTMLButtonElement>(null)
  const count = selectedFilters.size
  const scopeLabel = count === 0 ? t('search.scope.allDocuments') : (
    <>
      {t(`search.scope.${scopeMode}`)} · {t('search.scope.documentCount', { count })}
    </>
  )
  const {
    uploadDocs,
    bundledDocs,
    nonBundledGroups,
    otherGroups,
  } = splitDocumentGroupsBySource(groupedDocs)
  const showUploadedTree = Boolean(libraryOrganization && uploadDocs.length > 0)
  const documentListGroups = showUploadedTree ? otherGroups : nonBundledGroups
  const hasFolderTree = bundledDocs.length > 0 || showUploadedTree
  const selectedFilterUrls = useMemo(() => {
    const collator = new Intl.Collator(i18n.resolvedLanguage ?? i18n.language, {
      numeric: true,
      sensitivity: 'base',
    })
    return Array.from(selectedFilters).sort((a, b) => collator.compare(
      filterTitleByUrl.get(a) ?? a,
      filterTitleByUrl.get(b) ?? b,
    ))
  }, [filterTitleByUrl, i18n.language, i18n.resolvedLanguage, selectedFilters])

  const chips = count > 0 && (
    <div className="active-filters" tabIndex={0} aria-label={t('search.scope.selectedFiltersLabel')}>
      {selectedFilterUrls.map((url) => {
        const title = filterTitleByUrl.get(url) ?? url
        const duplicated = selectedFilterUrls.some(other => other !== url && filterTitleByUrl.get(other) === title)
        const doc = duplicated ? groupedDocs.flatMap(group => group.docs).find(item => item.url === url) : undefined
        const label = doc?.originalFileName && doc.originalFileName !== title ? `${title} · ${doc.originalFileName}` : title
        return (
          <span key={url} className="filter-tag">
            <bdi>{label}</bdi>
            <button
              type="button"
              className="filter-tag-remove"
              aria-label={t('search.scope.removeFilter', { title: label })}
              onClick={event => {
                if (count === 1 || count === 4) {
                  scopeToggle.current?.focus()
                } else if (document.activeElement === event.currentTarget) {
                  event.currentTarget.closest<HTMLElement>('.active-filters')?.focus()
                }
                onToggleFilter(url)
              }}
            >
              &times;
            </button>
          </span>
        )
      })}
    </div>
  )

  return (
    <div className="search-scope">
      <Panel
        className="document-browser-panel search-scope-panel"
        ariaLabel={t('search.scope.ariaLabel')}
        toggleRef={scopeToggle}
        title={(
          <span className="search-scope-title">
            <svg className="search-scope-title-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
              <path d="M4 5h16l-6.5 7.5V19l-3 1.5v-8Z" />
            </svg>
            {t('search.scope.title')}
          </span>
        )}
        meta={scopeLabel}
        defaultOpen={false}
      >
        {count > 3 && chips}
        <div className="documents-list-header">
          <input
            type="text"
            dir="auto"
            className="document-filter-input"
            aria-label={t('search.scope.filterPlaceholder')}
            placeholder={t('search.scope.filterPlaceholder')}
            value={documentFilter}
            onChange={(e) => onFilterChange(e.target.value)}
          />
          <div className="search-scope-mode" role="group" aria-label={t('search.scope.modeLabel')}>
            {(['include', 'exclude'] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                aria-pressed={scopeMode === mode}
                onClick={() => onScopeModeChange(mode)}
              >
                {t(`search.scope.${mode}`)}
              </button>
            ))}
          </div>
        </div>

        {showUploadedTree && libraryOrganization && (
          <UploadedLibraryTree
            mode="filter"
            documents={uploadDocs}
            organization={libraryOrganization}
            filterActive={docFilterLower.length > 0}
            selectedFilters={selectedFilters}
            onToggleFilter={onToggleFilter}
            onToggleAllInGroup={onToggleAllInGroup}
          />
        )}

        {bundledDocs.length > 0 && (
          <BundledDocumentTree
            mode="filter"
            documents={bundledDocs}
            filterActive={docFilterLower.length > 0}
            selectedFilters={selectedFilters}
            onToggleFilter={onToggleFilter}
            onToggleAllInGroup={onToggleAllInGroup}
          />
        )}

        {(documentListGroups.length > 0 || !hasFolderTree) && (
          <DocumentList
            selectable
            groupedDocs={documentListGroups}
            collapsedAuthors={collapsedAuthors}
            docFilterLower={docFilterLower}
            selectedFilters={selectedFilters}
            onToggleAuthor={onToggleAuthor}
            onToggleFilter={onToggleFilter}
            onToggleAllInGroup={onToggleAllInGroup}
          />
        )}
      </Panel>

      {count > 0 && (
        <div className="search-scope-selection">
          <button type="button" className="clear-filters" onClick={() => {
            scopeToggle.current?.focus()
            onClearFilters()
          }}>{t('search.scope.clear')}</button>
          {count <= 3 && chips}
        </div>
      )}
    </div>
  )
}
