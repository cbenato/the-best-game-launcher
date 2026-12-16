import { useState } from 'react'
import Button from './Button'
import { linkItems } from './api'
import type { ItemActions } from './Card'
import { SOURCE_LABEL, type Item } from './data'
import { squash } from './library'
import { search } from './search'
import { t } from './i18n'

const place = (i: Item) => i.console ?? SOURCE_LABEL[i.source]

/** The same game in another store: open through any of them, join and separate. */
export default function Copies({ item, items, actions, onChange, onError }: {
  item: Item
  items: Item[]
  actions: ItemActions
  onChange: () => void
  onError: (e: unknown) => void
}) {
  const [query, setQuery] = useState<string>()
  const run = (copy: string, main: string | null) =>
    linkItems(copy, main).then(() => {
      setQuery(undefined)
      onChange()
    }, onError)
  const others = items.filter((i) => i.id !== item.id)
  const same = others.filter((i) => squash(i.name) === squash(item.name))
  const found = query ? search(query, others).slice(0, 8) : same
  const copies = item.copies ?? []
  return (
    <section>
      <h3>{t('In other stores')}</h3>
      {copies.length > 0 && (
        <ul className="rows">
          {[item, ...copies].map((c) => {
            const away = c === item ? c.gone : c.missing
            return (
              <li key={c.id}>
                <span>{place(c)}<small>{away ? t('Not installed') : c.name}</small></span>
                <Button icon="play" disabled={away} onClick={() => actions.playFrom(item, c)}>{t('Play this one')}</Button>
                {c !== item && <Button icon="split" variant="subtle" onClick={() => run(c.id, null)}>{t('Split')}</Button>}
              </li>
            )
          })}
        </ul>
      )}
      {(query !== undefined || same.length > 0) && (
        <ul className="rows">
          {found.map((i) => (
            <li key={i.id}>
              <span>{i.name}<small>{place(i)}</small></span>
              <Button icon="link" onClick={() => run(i.id, item.id)}>{t('Join with this one')}</Button>
            </li>
          ))}
        </ul>
      )}
      {query === undefined ? (
        <div className="actions"><Button icon="link" onClick={() => setQuery('')}>{t('Join with another item')}</Button></div>
      ) : (
        <div className="field">
          <input autoFocus aria-label={t('Find the other item')} placeholder={t('Name of the other item')} value={query} onChange={(e) => setQuery(e.target.value)} />
          <Button variant="subtle" onClick={() => setQuery(undefined)}>{t('Cancel')}</Button>
        </div>
      )}
    </section>
  )
}
