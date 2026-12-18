import { useTranslation } from 'react-i18next'
import { SearchOptionMenu } from '../../components/SearchTab/SearchOptionMenu'
import type { ExplorationViewController } from './useExplorationView'

export function ConceptualViewMenu({ exploration, onChange }: {
  exploration: ExplorationViewController
  onChange?: () => void
}) {
  const { t } = useTranslation()
  const options = [
    {
      id: 'list',
      label: t('search.exploration.list'),
    },
    {
      id: 'map',
      label: t('search.exploration.neighborhood.title'),
    },
  ] as const
  const selected = options[exploration.showMap ? 1 : 0]
  return <SearchOptionMenu label={t('search.exploration.views')} options={options} selected={selected}
    onChange={next => {
      if (next !== selected.id) {
        onChange?.()
        exploration.saveView({
          position: exploration.position,
          showMap: next === 'map',
        })
      }
    }} />
}
