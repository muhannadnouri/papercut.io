import type { Ref } from 'react'
import { useTranslation } from 'react-i18next'
import type { AuthorGroup } from '../../hooks/useDocumentFilters'
import type { DocumentInfo } from '../../types/search'
import { BookCard } from './BookCard'
import { BundledDocumentTree } from '../BundledDocumentTree/BundledDocumentTree'
import { splitDocumentGroupsBySource } from '../DocumentBrowser/documentGroups'
import { DocumentList } from '../DocumentList/DocumentList'
import {
  BookIcon,
  DocumentIcon,
} from '../icons'
import { isBookDocument } from './libraryCategories'
import './LibraryGalleryView.css'

export type LibraryGalleryCategory = 'books' | 'documents'

interface LibraryGalleryViewProps {
  categoryGroupRef?: Ref<HTMLDivElement>
  category: LibraryGalleryCategory
  bookmarkedDocumentUrls: ReadonlySet<string>
  collapsedAuthors: Set<string>
  docFilterLower: string
  groupedDocs: AuthorGroup[]
  savedAudiobookDocumentUrls: ReadonlySet<string>
  documentOpening?: boolean
  mutationDisabled?: boolean
  openingDocumentUrl?: string
  emptyMessage: string
  onCategoryChange: (category: LibraryGalleryCategory) => void
  onDeleteDocument?: (doc: DocumentInfo) => void | Promise<void>
  onToggleAuthor: (author: string) => void
  onViewDocument: (url: string) => void
}

/** Present cover-friendly formats visually while reusing the existing dense
 * document list for formats that do not have useful cover art. */
export function LibraryGalleryView({
  category,
  categoryGroupRef,
  bookmarkedDocumentUrls,
  collapsedAuthors,
  docFilterLower,
  groupedDocs,
  savedAudiobookDocumentUrls,
  documentOpening = false,
  mutationDisabled = false,
  openingDocumentUrl,
  emptyMessage,
  onCategoryChange,
  onDeleteDocument,
  onToggleAuthor,
  onViewDocument,
}: LibraryGalleryViewProps) {
  const { t } = useTranslation()
  const bookGroups = filterGroups(groupedDocs, isBookDocument)
  const documentGroups = filterGroups(groupedDocs, (doc) => !isBookDocument(doc))
  const { bundledDocs, nonBundledGroups } = splitDocumentGroupsBySource(documentGroups)
  const books = bookGroups.flatMap((group) => group.docs)
  const documentCount = documentGroups.reduce((total, group) => total + group.docs.length, 0)

  return (
    <div className="library-gallery-view">
      <div className="library-gallery-categories" ref={categoryGroupRef} role="group" aria-label={t('library.documents.categoryLabel')}>
        <CategoryButton
          category="books"
          active={category === 'books'}
          label={t('library.documents.books', { count: books.length })}
          onClick={() => onCategoryChange('books')}
        />
        <CategoryButton
          category="documents"
          active={category === 'documents'}
          label={t('library.documents.documentCategory', { count: documentCount })}
          onClick={() => onCategoryChange('documents')}
        />
      </div>

      {category === 'books' ? (
        books.length > 0 ? (
          <div className="library-book-grid">
            {books.map((doc) => (
              <BookCard
                key={doc.url}
                doc={doc}
                hasBookmark={bookmarkedDocumentUrls.has(doc.url)}
                hasSavedAudio={savedAudiobookDocumentUrls.has(doc.url)}
                opening={openingDocumentUrl === doc.url}
                disabled={documentOpening || mutationDisabled}
                bookmarkLabel={t('library.documents.bookmarked')}
                openingLabel={t('common.opening')}
                savedAudioLabel={t('library.documents.savedAudioAvailable')}
                textRecognitionRequiredLabel={t('library.documents.textRecognitionRequired')}
                onOpen={onViewDocument}
              />
            ))}
          </div>
        ) : (
          <p className="no-results">{groupedDocs.length === 0 ? emptyMessage : t('library.documents.emptyBooks')}</p>
        )
      ) : (
        <>
          {bundledDocs.length > 0 && (
            <BundledDocumentTree
              documents={bundledDocs}
              filterActive={docFilterLower.length > 0}
              documentOpening={documentOpening}
              openingDocumentUrl={openingDocumentUrl}
              onViewDocument={onViewDocument}
            />
          )}

          {(nonBundledGroups.length > 0 || bundledDocs.length === 0) && (
            <DocumentList
              groupedDocs={nonBundledGroups}
              collapsedAuthors={collapsedAuthors}
              docFilterLower={docFilterLower}
              emptyMessage={groupedDocs.length === 0 ? emptyMessage : t('library.documents.emptyCategoryDocuments')}
              onToggleAuthor={onToggleAuthor}
              onViewDocument={onViewDocument}
              onDeleteDocument={onDeleteDocument}
              deleteDisabled={documentOpening || mutationDisabled}
              openingDocumentUrl={openingDocumentUrl}
              viewDisabled={documentOpening}
            />
          )}
        </>
      )}
    </div>
  )
}

function CategoryButton({ category, active, label, onClick }: { category: LibraryGalleryCategory;
  active: boolean;
  label: string;
  onClick: () => void }) {
  return (
    <button
      type="button"
      className={active ? 'library-gallery-category active' : 'library-gallery-category'}
      aria-pressed={active}
      onClick={onClick}
    >
      {category === 'books' ? <BookIcon /> : <DocumentIcon />}
      <span>{label}</span>
    </button>
  )
}

function filterGroups(groups: AuthorGroup[], include: (doc: DocumentInfo) => boolean): AuthorGroup[] {
  return groups
    .map((group) => ({
      ...group,
      docs: group.docs.filter(include),
    }))
    .filter((group) => group.docs.length > 0)
}
