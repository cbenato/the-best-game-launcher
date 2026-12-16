import type { Session } from './api'
import Cover from './Cover'
import type { Item } from './data'
import { duration } from './format'
import { recap } from './period'
import { locale, t } from './i18n'

/** A year in review. */
export default function Recap({ sessions, items, year, onOpen }: { sessions: Session[]; items: Item[]; year: number; onOpen: (i: Item) => void }) {
  const r = recap(sessions, year)
  const beaten = items.filter((i) => i.finished && new Date(i.finished * 1000).getFullYear() === year)
  const find = (id?: string) => items.find((i) => i.id === id || i.copies?.some((c) => c.id === id))
  if (r.sessions === 0 && beaten.length === 0) {
    return <><h2>{t('Your year: ')}{year}</h2><p className="muted">{t('Nothing recorded this year yet. Play through the launcher and come back.')}</p></>
  }
  const top = find(r.top[0]?.id)
  const day = (s: number) => new Date(s * 1000).toLocaleDateString(locale, { day: 'numeric', month: 'long' })
  const cards: [string, string, string][] = [
    [t('Time played'), duration(r.seconds), r.days === 1 ? t('on 1 day') : t('on {0} days', r.days)],
    [t('Different games'), String(r.games), r.sessions === 1 ? t('1 session') : t('{0} sessions', r.sessions)],
    [t('Beaten#count'), String(beaten.length), beaten.length > 0 ? beaten.map((b) => b.name).slice(0, 3).join(', ') : t('There is still time')],
    ...(r.longest ? [[t('Longest session'), duration(r.longest.seconds), `${find(r.longest.item_id)?.name ?? t('Game not in the library')}, ${day(r.longest.started)}`] as [string, string, string]] : []),
    ...(r.streak > 1 ? [[t('Days in a row'), String(r.streak), t('your longest streak')] as [string, string, string]] : []),
    ...(r.month ? [[t('Top month'), r.month.name, duration(r.month.seconds)] as [string, string, string]] : []),
  ]
  return (
    <>
      <h2>{t('Your year: ')}{year}</h2>
      <div className="recap">
        {top && (
          <button className="champion" onClick={() => onOpen(top)}>
            <Cover item={top} />
            <span><small>{t('Game of the year')}</small><b>{top.name}</b>{duration(r.top[0].seconds)}</span>
          </button>
        )}
        {cards.map(([title, value, detail]) => (
          <div key={title}><small>{title}</small><b>{value}</b><span>{detail}</span></div>
        ))}
      </div>
    </>
  )
}
