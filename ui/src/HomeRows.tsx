// Rows of the home screen that are not games: live TV and the streaming apps.
import { useEffect, useState } from 'react'
import { siteArt, siteIcon, streamingApps, type StreamingApp } from './api'
import type { Item } from './data'
import { heroOf } from './useDetails'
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

/** Streaming services: their Windows app when installed, otherwise their site. */
export function useStreaming(): StreamingApp[] {
  const [apps, setApps] = useState<StreamingApp[]>([])
  useEffect(() => {
    let alive = true
    streamingApps()
      .then((list) => {
        if (!alive) return
        setApps(list)
        const update = (id: string, change: Partial<StreamingApp>) => alive && setApps((all) => all.map((a) => (a.id === id ? { ...a, ...change } : a)))
        // Sites without a share picture (Netflix, Prime Video) show their own icon instead.
        for (const app of list.filter((a) => !a.art && a.site)) {
          siteArt(app.id)
            .then((art) => art ?? (app.icon && !app.app ? undefined : siteIcon(app.site).then((found) => found && update(app.id, found)).then(() => undefined)))
            .then((art) => art && update(app.id, { art }), () => undefined)
        }
      })
      .catch(() => undefined)
    return () => {
      alive = false
    }
  }, [])
  return apps
}

/** The large art of the first of these games that has one; else its cover. */
export function useArt(list: Item[]): string | undefined {
  const [art, setArt] = useState<string>()
  const key = list.slice(0, 4).map((i) => i.id).join('|')
  useEffect(() => {
    let alive = true
    const tryNext = async () => {
      for (const item of list.slice(0, 4)) {
        const hero = await heroOf(item)
        if (hero) return hero
      }
      return list.find((i) => i.cover)?.cover
    }
    tryNext().then((src) => alive && setArt(src), () => undefined)
    return () => {
      alive = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key])
  return art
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

/** Each service's tile color: a dark tone, so the name stands out. */
const TINTS: Record<string, string> = {
  netflix: '#2a1416', prime: '#12233a', hbomax: '#1e1438', disney: '#0f1d3d', youtube: '#2a1414', twitch: '#21163a',
}

/** A place to go: a launcher section, a streaming service, an app. The name is written on the tile itself. */
export function LaunchTile({ name, detail, glyph, id, card, art, covers, logo, onOpen }: {
  name: string
  detail: string
  /** Picture behind the name. A service's picture already shows its name, so the text steps aside. */
  art?: string
  /** Game covers side by side, sharper than a stretched one. */
  covers?: string[]
  /** The service's icon, large in the middle, when there is no picture. */
  logo?: string
  /** Drawing for the launcher's own sections. */
  glyph?: Glyph
  /** Streaming service id: picks its color, and lets the controller hide it. */
  id?: string
  /** Library item id: the item's menu, favorite and hide keys work on it. */
  card?: string
  onOpen: () => void
}) {
  const kind = glyph === 'add' ? 'launch add' : glyph ? 'launch section' : 'launch'
  const [broken, setBroken] = useState(false)
  const picture = art && !broken
  const pictured = picture || (covers && covers.length > 0) || (!picture && logo)
  const branded = (picture || logo) && !glyph
  return (
    <button className={`tile ${kind}${pictured ? ' pictured' : ''}${branded ? ' branded' : ''}`} style={id && TINTS[id] ? { background: TINTS[id] } : undefined} data-app={id} data-card={card} onClick={onOpen} aria-label={`${name}, ${detail}`}>
      {picture && <img className="launch-art" src={art} alt="" loading="lazy" onError={() => setBroken(true)} />}
      {!picture && logo && <img className="launch-logo" src={logo} alt="" />}
      {!picture && covers && covers.length > 0 && (
        <span className="launch-covers" aria-hidden="true">
          {covers.map((src) => <img key={src} src={src} alt="" loading="lazy" />)}
        </span>
      )}
      {glyph && glyph !== 'add' && <svg className="launch-glyph" viewBox="0 0 24 24" aria-hidden="true">{GLYPHS[glyph]}</svg>}
      <span className="launch-text">
        {!branded && <strong>{glyph === 'add' ? `+ ${name}` : name}</strong>}
        <small>{detail}</small>
      </span>
    </button>
  )
}
