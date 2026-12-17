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
          siteIcon(app.site).then((icon) => alive && icon && setApps((all) => all.map((a) => (a.id === app.id ? { ...a, icon } : a))), () => undefined)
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
export function useSiteIcons(items: Item[]): Record<string, string> {
  const [icons, setIcons] = useState<Record<string, string>>({})
  const missing = items.filter((i) => i.kind === 'site' && !i.icon && !i.cover).map((i) => i.id).join('\n')
  useEffect(() => {
    let alive = true
    for (const id of missing.split('\n').filter(Boolean)) {
      getShortcut(id)
        .then((s) => siteIcon(s.target))
        .then((icon) => alive && icon && setIcons((all) => ({ ...all, [id]: icon })), () => undefined)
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

/** An app or site: its own icon on a plain background, and the name. */
export function AppTile({ name, icon, detail, id, card, onOpen }: {
  name: string
  icon?: string
  detail: string
  /** Streaming service id, for hiding it with the controller. */
  id?: string
  /** Library item id: the item's menu, favorite and hide keys work on it. */
  card?: string
  onOpen: () => void
}) {
  return (
    <button className="tile tile-app" data-app={id} data-card={card} onClick={onOpen} aria-label={`${name}, ${detail}`}>
      <span className="tile-art">{icon ? <img src={icon} alt="" /> : <b>{name.slice(0, 1)}</b>}</span>
      <span className="tile-text">
        <strong>{name}</strong>
        <small>{detail}</small>
      </span>
    </button>
  )
}

/** A tile that leads somewhere else: the full guide, adding an app. */
export function MoreTile({ name, detail, onOpen }: { name: string; detail: string; onOpen: () => void }) {
  return (
    <button className="tile tile-more" onClick={onOpen}>
      <span className="tile-art"><b>+</b></span>
      <span className="tile-text">
        <strong>{name}</strong>
        <small>{detail}</small>
      </span>
    </button>
  )
}
