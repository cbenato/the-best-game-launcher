import Cover from './Cover'
import Icon from './Icon'
import { canInstall, SOURCE_LABEL, type Item, type Status } from './data'
import { readable } from './prefs'
import { t } from './i18n'

/** What can be done with an item, in any view. */
export interface ItemActions {
  play: (item: Item) => void
  /** Opens through one of the game's copies. */
  playFrom: (item: Item, copy: Item) => void
  open: (item: Item) => void
  /** Asks the store to install. */
  install: (item: Item) => void
  /** Shows several covers to choose from. */
  cover: (item: Item) => void
  /** Edits the badge and the custom fields. */
  mark: (item: Item) => void
  pin: (item: Item) => void
  /** Removes from the list a game that is no longer installed. */
  remove: (item: Item) => void
  favorite: (item: Item, on: boolean) => void
  hide: (item: Item) => void
  edit: (item: Item) => void
  status: (item: Item, status: Status | null, finished?: number) => void
}

export const playLabel = (item: Item) =>
  item.starting ? t('Starting…') : item.running ? t('Running') : item.kind && item.kind !== 'game' ? t('Open') : t('Play')

export function Star({ on }: { on?: boolean }) {
  return (
    <svg className="star" viewBox="0 0 24 24" aria-hidden="true" fill={on ? 'currentColor' : 'none'}>
      <path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.9L3.5 9.7l5.9-.8z" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
    </svg>
  )
}

/** Badge of the game running now. */
export const RunningBadge = () => <span className="badge running">{t('Running')}</span>

/** Card with a 2:3 cover. Click opens the page; Enter and the A button play. */
export default function Card({ item, actions, onFocus, selected, onSelect }: {
  item: Item
  actions: ItemActions
  onFocus?: () => void
  selected?: boolean
  /** In bulk editing, clicking and pressing Enter select the card. */
  onSelect?: (item: Item) => void
}) {
  const star = item.favorite ? t('Remove from favorites') : t('Favorite')
  return (
    <article className={['card', item.missing && 'missing', selected && 'selected', item.hidden && 'dim'].filter(Boolean).join(' ')} aria-selected={onSelect && (selected ?? false)} data-card={item.id} tabIndex={0} aria-label={item.name} onFocus={onFocus}>
      <Cover item={item} onClick={() => (onSelect ?? actions.open)(item)}>
        <div className={item.favorite ? 'card-tools starred' : 'card-tools'} onClick={(e) => e.stopPropagation()}>
          <button tabIndex={-1} title={`${star} (F)`} aria-label={star} onClick={() => actions.favorite(item, !item.favorite)}>
            <Star on={item.favorite} />
          </button>
        </div>
        {item.running ? <RunningBadge /> : item.starting ? <span className="badge">{t('Starting…')}</span> : item.missing && <span className="badge">{t('Not installed')}</span>}
        {item.badge && <span className="badge own" style={{ background: item.color, color: item.color && readable(item.color) }}>{item.badge}</span>}
        <button
          className="play"
          tabIndex={-1}
          onClick={(e) => {
            e.stopPropagation()
            ;(onSelect ?? (canInstall(item) ? actions.install : item.missing ? actions.open : actions.play))(item)
          }}
        >
          <Icon name={onSelect ? (selected ? 'close' : 'check') : canInstall(item) ? 'install' : item.missing ? 'info' : 'play'} />
          {onSelect ? (selected ? t('Deselect') : t('Choose')) : canInstall(item) ? t('Install') : item.missing ? t('Details') : playLabel(item)}
        </button>
      </Cover>
      <h3>{item.name}</h3>
      <p>{[item.console ?? SOURCE_LABEL[item.source], ...(item.copies ?? []).map((c) => c.console ?? SOURCE_LABEL[c.source])].join(t(' and '))}</p>
    </article>
  )
}
