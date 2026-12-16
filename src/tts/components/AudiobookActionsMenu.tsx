import { MenuItem } from 'react-aria-components'
import { SavedItemActions } from '../../components/SavedItemActions/SavedItemActions'
import type { TFunction } from 'i18next'
import { TrashIcon } from '../../components/TrashIcon/TrashIcon'
import type { NativeAudiobookExportFormat } from '../api/nativeTts'
import type { SavedAudiobookRecord } from '../storage/AudiobookLibrary'
import { SILMA_MODEL_ID } from '../types'

interface AudiobookActionsMenuProps {
  t: TFunction
  record: SavedAudiobookRecord
  options: Array<{ format: NativeAudiobookExportFormat;
    label: string;
    code: string }>
  open: boolean
  disabled: boolean
  onOpenChange: (open: boolean) => void
  onExport: (format: NativeAudiobookExportFormat) => void
  onDelete: () => void
}

/** Portal placement avoids clipped menus; stale PDF exports stay disabled while opening/deletion remain available. */
export function AudiobookActionsMenu({
  t,
  record,
  options,
  open,
  disabled,
  onOpenChange,
  onExport,
  onDelete,
}: AudiobookActionsMenuProps) {
  return (
    <SavedItemActions label={t('common.moreActions')} open={open} disabled={disabled} onOpenChange={onOpenChange}
      note={<>
        <span>{t('tts.audiobooks.aiSharedNote')}</span>
        {record.modelId === SILMA_MODEL_ID && <span>{t('tts.audiobooks.referenceVoiceNote')}</span>}
      </>}
    >
      {options.map((option) => (
        <MenuItem
          key={option.format}
          id={option.format}
          className="saved-item-actions-option"
          textValue={option.label}
          isDisabled={Boolean(record.requiresRegeneration)}
          onAction={() => onExport(option.format)}
        >
          <span>{option.label}</span>
          <small>
            {t('tts.audiobooks.exportAs')} · <code>{option.code}</code>
          </small>
        </MenuItem>
      ))}
      <MenuItem
        id="delete"
        className="saved-item-actions-option saved-item-actions-option-danger"
        textValue={t('tts.audiobooks.delete')}
        onAction={onDelete}
      >
        <TrashIcon className="saved-item-actions-option-icon" />
        <span>{t('tts.audiobooks.delete')}</span>
      </MenuItem>
    </SavedItemActions>
  )
}
