import { useState } from 'react'
import Button from './Button'
import { deleteCollection, type Collection } from './api'
import type { Item } from './data'
import type { Section } from './library'
import { FIELDS, type Field } from './prefs'
import { t } from './i18n'

interface Props {
  /** All sections, in the current order, including hidden ones. */
  sections: { id: Section; label: string; hidden: boolean }[]
  onOrder: (order: Section[]) => void
  onToggle: (s: Section) => void
  hiddenFields: Field[]
  onFields: (hidden: Field[]) => void
  collections: Collection[]
  onCollections: () => void
  hidden: Item[]
  onShow: (item: Item) => void
  showHidden: boolean
  onShowHidden: (on: boolean) => void
  views: string[]
  onRemoveView: (name: string) => void
}

/** Sections, collections and hidden items. */
export default function LibrarySettings({ sections, onOrder, onToggle, hiddenFields, onFields, collections, onCollections, hidden, onShow, showHidden, onShowHidden, views, onRemoveView }: Props) {
  const [message, setMessage] = useState('')
  /** Collection awaiting confirmation to be deleted. */
  const [confirming, setConfirming] = useState<number>()
  const removeCollection = async (id: number) => {
    if (confirming !== id) return setConfirming(id)
    try {
      await deleteCollection(id)
      onCollections()
    } catch (e) {
      setMessage(String(e))
    }
  }
  const step = (n: number, by: 1 | -1) => {
    const ids = sections.map((s) => s.id)
    ;[ids[n], ids[n + by]] = [ids[n + by], ids[n]]
    onOrder(ids)
  }
  return (
    <>
      <h3>{t('Sections')}</h3>
      <p>{t('You can also drag the sections in the top bar.')}</p>
      <ul className="rows">
        {sections.map((s, n) => (
          <li key={s.id}>
            <label>
              <input type="checkbox" checked={!s.hidden} disabled={s.id === 'all'} onChange={() => onToggle(s.id)} />
              <span>{s.label}</span>
            </label>
            <Button size="s" icon="up" variant="subtle" disabled={n === 0} aria-label={t('Move {0} up', s.label)} onClick={() => step(n, -1)}>{t('Up')}</Button>
            <Button size="s" icon="down" variant="subtle" disabled={n === sections.length - 1} aria-label={t('Move {0} down', s.label)} onClick={() => step(n, 1)}>{t('Down')}</Button>
          </li>
        ))}
      </ul>
      <h3>{t('Game page')}</h3>
      <p>{t('What each game’s page shows.')}</p>
      <ul className="rows two">
        {(Object.keys(FIELDS) as Field[]).map((f) => (
          <li key={f}>
            <label>
              <input
                type="checkbox"
                checked={!hiddenFields.includes(f)}
                onChange={(e) => onFields(e.target.checked ? hiddenFields.filter((x) => x !== f) : [...hiddenFields, f])}
              />
              <span>{FIELDS[f]}</span>
            </label>
          </li>
        ))}
      </ul>
      <h3>{t('Collections')}</h3>
      {collections.length === 0 && <p>{t('No collections. Create one on a game’s page.')}</p>}
      <ul className="rows">
        {collections.map((c) => (
          <li key={c.id}>
            <span>{c.name} <small>{c.items.length === 1 ? t('1 game') : t('{0} games', c.items.length)}</small></span>
            <Button icon="trash" variant={confirming === c.id ? 'confirm' : 'danger'} aria-label={t('Delete the collection {0}', c.name)} onClick={() => removeCollection(c.id)}>
              {confirming === c.id ? t('Confirm deletion') : t('Delete')}
            </Button>
          </li>
        ))}
      </ul>
      <p role="status">{message}</p>
      <h3>{t('Saved views')}</h3>
      {views.length === 0 && <p>{t('No views. Set up a filter in a section and use “Save view”.')}</p>}
      <ul className="rows">
        {views.map((name) => (
          <li key={name}>
            <span>{name}</span>
            <Button icon="trash" variant="danger" aria-label={t('Delete view {0}', name)} onClick={() => onRemoveView(name)}>{t('Delete')}</Button>
          </li>
        ))}
      </ul>
      <h3>{t('Hidden items')}</h3>
      <label className="check">
        <input type="checkbox" checked={showHidden} onChange={(e) => onShowHidden(e.target.checked)} />
        {t('Show hidden items in the grid, dimmed')}
      </label>
      {hidden.length === 0 && <p>{t('No hidden items.')}</p>}
      <ul className="rows">
        {hidden.map((i) => (
          <li key={i.id}>
            <span>{i.name}</span>
            <Button icon="eye" aria-label={t('Show {0}', i.name)} onClick={() => onShow(i)}>{t('Show')}</Button>
          </li>
        ))}
      </ul>
    </>
  )
}
