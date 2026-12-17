// Rows of the home screen that are not games: live TV and the streaming apps.
import { useEffect, useState } from 'react'
import { getShortcut, siteIcon, streamingApps, type StreamingApp } from './api'
import type { Item } from './data'
import { clock, onNow, shown, tvChannels, tvNow, tvSources, type Channel, type Shows } from './tvApi'
import { t } from './i18n'

const MINUTE = 60_000

export interface HomeTv {
  /** There is at least one IPTV list. */
  ready: boolean
  channels: Channel[]
  shows: Shows
  /** Channel key → when it was last watched. */
  watched: Map<string, number>
  now: number
}

/** Channels and what is on now, refreshed every minute. Without lists, nothing appears. */
export function useHomeTv(): HomeTv {
  const [tv, setTv] = useState<HomeTv>(() => ({ ready: false, channels: [], shows: {}, watched: new Map(), now: Date.now() / 1000 }))
  useEffect(() => {
    let alive = true
    Promise.all([tvSources(), tvChannels()])
      .then(([sources, data]) => {
        if (alive) setTv({ ready: sources.length > 0, channels: shown(data.channels), shows: data.now, watched: new Map(data.watched), now: Date.now() / 1000 })
      })
      .catch(() => undefined)
    const timer = setInterval(() => {
      tvNow().then((shows) => alive && setTv((old) => ({ ...old, shows, now: Date.now() / 1000 })), () => undefined)
    }, MINUTE)
    return () => {
      alive = false
      clearInterval(timer)
    }
  }, [])
  return tv
}

/** Favorite channels; without favorites, the ones watched last. */
export function tvRow(tv: HomeTv, limit = 15): Channel[] {
  const favorites = tv.channels.filter((c) => c.favorite)
  if (favorites.length > 0) return favorites.slice(0, limit)
  return [...tv.watched.keys()].flatMap((k) => tv.channels.find((c) => c.key === k) ?? []).slice(0, limit)
}

/** Streaming services, with the site icons arriving as they are read. */
export function useStreaming(): StreamingApp[] {
  const [apps, setApps] = useState<StreamingApp[]>([])
  useEffect(() => {
    let alive = true
    streamingApps()
      .then((list) => {
        if (!alive) return
        setApps(list)
        for (const app of list.filter((a) => !a.icon && a.site)) {
          siteIcon(app.site).then((found) => alive && found && setApps((all) => all.map((a) => (a.id === app.id ? { ...a, ...found } : a))), () => undefined)
        }
      })
      .catch(() => undefined)
    return () => {
      alive = false
    }
  }, [])
  return apps
}

/** Icons of the person's own site shortcuts, which the library does not read from the internet. */
export function useSiteIcons(items: Item[]): Record<string, { icon: string; color?: string }> {
  const [icons, setIcons] = useState<Record<string, { icon: string; color?: string }>>({})
  const missing = items.filter((i) => i.kind === 'site' && !i.icon && !i.cover).map((i) => i.id).join('\n')
  useEffect(() => {
    let alive = true
    for (const id of missing.split('\n').filter(Boolean)) {
      getShortcut(id)
        .then((s) => siteIcon(s.target))
        .then((found) => alive && found && setIcons((all) => ({ ...all, [id]: found })), () => undefined)
    }
    return () => {
      alive = false
    }
  }, [missing])
  return icons
}

/** A live channel: logo, name, what is on now and its progress. `tall` matches a game card. */
export function ChannelTile({ channel: c, shows, now, tall, onPlay, onFocus }: {
  channel: Channel
  shows: Shows
  now: number
  tall?: boolean
  onPlay: () => void
  onFocus?: () => void
}) {
  const on = onNow(shows[c.key], now)
  return (
    <button className={tall ? 'tile tall' : 'tile'} data-channel={c.key} onClick={onPlay} onFocus={onFocus} aria-label={on ? t('{0}, now: {1}', c.name, on.title) : c.name}>
      <span className="tile-art">
        {c.logo ? <img src={c.logo} alt="" loading="lazy" onError={(e) => (e.currentTarget.style.visibility = 'hidden')} /> : <b>{c.name.slice(0, 2)}</b>}
      </span>
      <span className="tile-live">{t('LIVE')}</span>
      <span className="tile-text">
        <strong>{c.name}</strong>
        <small>{on ? `${on.title} · ${t('until {0}', clock(on.stop))}` : c.group}</small>
      </span>
      {on && <progress max={on.stop - on.start} value={now - on.start} aria-hidden="true" />}
    </button>
  )
}

const GLYPHS = {
  games: <><rect x="2.5" y="7" width="19" height="11" rx="5.5" /><path d="M7.5 10.5v4M5.5 12.5h4" /><circle cx="15.5" cy="11.5" r=".6" /><circle cx="17.5" cy="13.5" r=".6" /></>,
  tv: <><rect x="2.5" y="5" width="19" height="13" rx="2" /><path d="M8 21h8M9 2l3 3 3-3" /></>,
  consoles: <><rect x="6" y="3" width="12" height="18" rx="2" /><path d="M9 7h6v5H9zM9 16h1M14 16h1" /></>,
  add: <path d="M12 6v12M6 12h12" />,
}
export type Glyph = keyof typeof GLYPHS

/** A place to go: a launcher section, a streaming service, an app. The icon or drawing fills the tile; the name goes under it. */
export function LaunchTile({ name, detail, icon, color, glyph, id, card, onOpen }: {
  name: string
  detail: string
  icon?: string
  /** Background of the tile: the icon's own, so the icon blends in. */
  color?: string
  /** Drawing for the launcher's own sections. */
  glyph?: Glyph
  /** Streaming service id, for hiding it with the controller. */
  id?: string
  /** Library item id: the item's menu, favorite and hide keys work on it. */
  card?: string
  onOpen: () => void
}) {
  const kind = glyph ? (glyph === 'add' ? 'launch add' : 'launch section') : color ? 'launch filled' : 'launch'
  return (
    <button className={`tile ${kind}`} data-app={id} data-card={card} onClick={onOpen} aria-label={`${name}, ${detail}`}>
      <span className="launch-art" style={color ? { background: color } : undefined}>
        {glyph ? (
          <svg viewBox="0 0 24 24" aria-hidden="true">{GLYPHS[glyph]}</svg>
        ) : icon ? (
          <img src={icon} alt="" onLoad={(e) => e.currentTarget.classList.toggle('small', e.currentTarget.naturalWidth < 96)} />
        ) : (
          <b>{name.slice(0, 1)}</b>
        )}
      </span>
      <span className="tile-text">
        <strong>{name}</strong>
        <small>{detail}</small>
      </span>
    </button>
  )
}
