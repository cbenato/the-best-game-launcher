import { useEffect, useState } from 'react'
import { getDrives, getStorage, type Drive, type Space } from './api'
import Cover from './Cover'
import type { Item } from './data'
import { size } from './format'
import { t } from './i18n'

const SHOWN = 30

/** How much the games take up on each disk. */
export default function Storage({ items, onOpen, onError }: { items: Item[]; onOpen: (i: Item) => void; onError: (e: unknown) => void }) {
  const [data, setData] = useState<{ drives: Drive[]; games: Space[] }>()
  useEffect(() => {
    Promise.all([getDrives(), getStorage()]).then(([drives, games]) => setData({ drives, games }), onError)
  }, [onError])
  if (!data) return <p className="muted" role="status">{t('Adding up game sizes…')}</p>
  const all = items.flatMap((i) => [i, ...(i.copies ?? [])])
  const games = data.games
    .flatMap((g) => {
      const item = all.find((i) => i.id === g.id)
      return item && g.bytes > 0 ? [{ ...g, item }] : []
    })
    .sort((a, b) => b.bytes - a.bytes)
  const top = games[0]?.bytes ?? 1
  return (
    <>
      <h2>{t('Disk space')}</h2>
      <div className="drives">
        {data.drives.map((d) => {
          const mine = games.filter((g) => g.drive === d.name).reduce((n, g) => n + g.bytes, 0)
          const other = Math.max(0, d.total - d.free - mine)
          return (
            <div key={d.name}>
              <h3>{t('Drive ')}{d.name}</h3>
              <div className="disk" role="img" aria-label={t('Games {0}, other {1}, free {2}', size(mine), size(other), size(d.free))}>
                <i style={{ flexGrow: mine }} />
                <i className="other" style={{ flexGrow: other }} />
                <i className="free" style={{ flexGrow: d.free }} />
              </div>
              <p className="legend">
                <span><i />{t(' Games: ')}{size(mine)}</span>
                <span><i className="other" />{t(' Other: ')}{size(other)}</span>
                <span><i className="free" />{t(' Free: ')}{size(d.free)}</span>
              </p>
            </div>
          )
        })}
      </div>
      <h2>{t('Largest games')}</h2>
      <ol className="top-games">
        {games.slice(0, SHOWN).map((g) => (
          <li key={g.id}>
            <button onClick={() => onOpen(items.find((i) => i === g.item || i.copies?.includes(g.item)) ?? g.item)}>
              <Cover item={g.item} />
              <span>{g.item.name}<i style={{ transform: `scaleX(${g.bytes / top})` }} /></span>
              <small>{g.drive} {size(g.bytes)}</small>
            </button>
          </li>
        ))}
      </ol>
      <p className="muted">{t('To free up space, uninstall from the game’s store. Standalone shortcuts are not counted.')}</p>
    </>
  )
}
