import {
  Button,
  Menu,
  MenuItem,
  MenuTrigger,
  Popover,
} from 'react-aria-components'
import { ChevronIcon } from '../ChevronIcon/ChevronIcon'
import './SearchOptionMenu.css'

interface SearchOption<Key extends string> {
  id: Key
  label: string
}

export function SearchOptionMenu<Key extends string>({ label, options, selected, onChange }: {
  label: string
  options: readonly SearchOption<Key>[]
  selected: SearchOption<Key>
  onChange: (id: Key) => void
}) {
  return <MenuTrigger>
    <Button className="search-option-trigger" aria-label={`${label}: ${selected.label}`}>
      <ChevronIcon direction="down" />
    </Button>
    <Popover className="search-option-popover" placement="bottom start" offset={6} containerPadding={8} shouldFlip>
      <Menu className="search-option-menu" aria-label={label}
        selectionMode="single" disallowEmptySelection selectedKeys={[selected.id]} onAction={key => {
          const option = options.find(item => item.id === key)
          if (option) {
            onChange(option.id)
          }
        }}>
        {options.map(option => (
          <MenuItem key={option.id} id={option.id} className="search-option-item" textValue={option.label}>
            {({ isSelected }) => <>
              <span aria-hidden="true">{isSelected ? '✓' : ''}</span>
              <span dir="auto">{option.label}</span>
            </>}
          </MenuItem>
        ))}
      </Menu>
    </Popover>
  </MenuTrigger>
}
