import { memo } from 'react'
import { after, clock, onNow, type Channel, type Show } from './tvApi'
import { t } from './i18n'

/** A channel in a list: number, logo, name, what is on now with its progress, and what comes next. */
function ChannelRow({ channel: c, shows, now, current, onPlay, onFavorite }: {
  channel: Channel
  shows: Show[] | undefined
  now: number
  current?: boolean
  onPlay: () => void
  onFavorite: () => void
}) {
  const on = onNow(shows, now)
  const next = after(shows, now)
  return (
    <div className={c.hidden || c.group_hidden ? 'tv-row hidden' : 'tv-row'}>
      <button className="tv-row-main" aria-current={current || undefined} onClick={onPlay}>
        <span className="tv-number">{c.number ?? ''}</span>
        <span className="tv-logo-box">{c.logo ? <img className="tv-logo" src={c.logo} alt="" loading="lazy" onError={(e) => (e.currentTarget.style.visibility = 'hidden')} /> : <b>{c.name.slice(0, 2)}</b>}</span>
        <span className="tv-row-text">
          <strong>{c.name}</strong>
          {on ? (
            <>
              <span className="tv-row-show">{on.title}</span>
              <progress max={on.stop - on.start} value={now - on.start} aria-label={t('{0} until {1}', on.title, clock(on.stop))} />
            </>
          ) : (
            <span className="muted">{c.group}</span>
          )}
          {next && <small className="muted">{clock(next.start)} {next.title}</small>}
        </span>
      </button>
      <button className={c.favorite ? 'tv-fav on' : 'tv-fav'} aria-pressed={c.favorite} aria-label={c.favorite ? t('Remove from favorites') : t('Add to favorites')} title={c.favorite ? t('Remove from favorites') : t('Add to favorites')} onClick={onFavorite}>
        {c.favorite ? '★' : '☆'}
      </button>
    </div>
  )
}

export default memo(ChannelRow)
