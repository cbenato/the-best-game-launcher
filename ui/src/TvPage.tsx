import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import Button from './Button'
import ChannelRow from './ChannelRow'
import TvGuide from './TvGuide'
import TvPlayer, { type PlayerGroup } from './TvPlayer'
import TvSources from './TvSources'
import { onTvProgress, refreshTv, setChannelFavorite, setChannelHidden, setGroupHidden, shown, tvChannels, tvNow, tvSearch, tvSources, type Channel, type Show, type Shows, type TvSource, clock } from './tvApi'
import type { TvPrefs } from './prefs'
import { search as matches } from './search'
import { locale, t } from './i18n'
import './tv.css'

/** Now and next are asked again every minute. */
const TICK = 60_000

/** Live TV: groups on the left, channels with what is on now, the guide, and the player. */
export default function TvPage({ prefs, query, start, onPrefs, onError, onStarted, onDone }: {
  prefs: TvPrefs
  query: string
  /** Channel to open right away, chosen on the home screen. Closing its player calls `onDone`. */
  start?: string
  onPrefs: (change: Partial<TvPrefs>) => void
  onError: (e: unknown) => void
  onStarted?: () => void
  onDone?: () => void
}) {
  const fromHome = useRef(false)
  const [sources, setSources] = useState<TvSource[]>()
  const [channels, setChannels] = useState<Channel[]>([])
  const [shows, setShows] = useState<Shows>({})
  const [history, setHistory] = useState<string[]>([])
  const [mode, setMode] = useState<'live' | 'guide'>('live')
  const [managing, setManaging] = useState(false)
  const [refreshing, setRefreshing] = useState(false)
  const [progress, setProgress] = useState('')
  const [watching, setWatching] = useState<string>()
  const [showHidden, setShowHidden] = useState(false)
  const [found, setFound] = useState<[string, Show][]>([])
  const [now, setNow] = useState(() => Date.now() / 1000)

  const load = useCallback(async () => {
    const [list, data] = await Promise.all([tvSources(), tvChannels()])
    setSources(list)
    setChannels(data.channels)
    setShows(data.now)
    setHistory(data.history)
    return { list, data }
  }, [])

  const refresh = useCallback(
    async (id: number | null, stale: boolean) => {
      setRefreshing(true)
      try {
        const list = await refreshTv(id, stale)
        setSources(list)
        await load()
      } catch (e) {
        onError(e)
      } finally {
        setRefreshing(false)
        setProgress('')
      }
    },
    [load, onError],
  )

  // Opens with what is saved and refreshes lists older than a day in the background.
  useEffect(() => {
    load()
      .then(({ list, data }) => {
        if (start && data.channels.some((c) => c.key === start)) {
          fromHome.current = true
          setWatching(start)
          onStarted?.()
        } else if (prefs.resume && prefs.last && data.channels.some((c) => c.key === prefs.last)) setWatching(prefs.last)
        if (list.length > 0) refresh(null, true)
      })
      .catch(onError)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const unlisten = onTvProgress(({ source, step }) => {
      const name = sources?.find((s) => s.id === source)?.name ?? ''
      setProgress(step === 'channels' ? t('{0}: loading channels…', name) : step === 'guide' ? t('{0}: loading the guide…', name) : '')
    })
    return () => {
      unlisten.then((stop) => stop())
    }
  }, [sources])

  useEffect(() => {
    const timer = setInterval(() => {
      setNow(Date.now() / 1000)
      tvNow().then(setShows, () => undefined)
    }, TICK)
    return () => clearInterval(timer)
  }, [])

  useEffect(() => {
    if (query.trim().length < 2) return setFound([])
    const timer = setTimeout(() => tvSearch(query).then(setFound, () => setFound([])), 200)
    return () => clearTimeout(timer)
  }, [query])

  const groups = useMemo(() => {
    const seen = new Map<string, { source: number; group: string; count: number; hidden: boolean }>()
    for (const c of channels) {
      const id = `${c.source}:${c.group}`
      const g = seen.get(id)
      if (g) g.count++
      else seen.set(id, { source: c.source, group: c.group, count: 1, hidden: c.group_hidden })
    }
    return [...seen.entries()]
  }, [channels])
  const many = (sources?.length ?? 0) > 1
  const sourceName = (id: number) => sources?.find((s) => s.id === id)?.name ?? ''

  const inGroup = useCallback(
    (group: string) => {
      const pool = shown(channels, showHidden)
      return group === 'favorites' ? pool.filter((c) => c.favorite)
        : group === 'recent' ? history.flatMap((k) => pool.find((c) => c.key === k) ?? [])
        : group === 'all' ? pool
        : channels.filter((c) => `${c.source}:${c.group}` === group && (showHidden || !c.hidden))
    },
    [channels, history, showHidden],
  )
  const visible = useMemo(() => {
    const list = inGroup(prefs.group)
    return query.trim() ? matches(query, list) : list
  }, [inGroup, prefs.group, query])
  // The same groups, for the player's panel.
  const playerGroups = useMemo<PlayerGroup[]>(() => {
    if (!watching) return []
    const names: [string, string][] = [['all', t('All channels')], ['favorites', t('Favorites')], ['recent', t('Recent')]]
    for (const [id, g] of groups) {
      if (showHidden || !g.hidden) names.push([id, `${g.group || t('No group')}${many ? ` · ${sources?.find((s) => s.id === g.source)?.name ?? ''}` : ''}`])
    }
    return names.map(([id, name]) => ({ id, name, channels: inGroup(id) }))
  }, [watching, groups, showHidden, many, sources, inGroup])

  const favorite = useCallback(
    async (c: Channel) => {
      try {
        await setChannelFavorite(c.key, !c.favorite)
        setChannels((all) => all.map((x) => (x.key === c.key ? { ...x, favorite: !c.favorite } : x)))
      } catch (e) {
        onError(e)
      }
    },
    [onError],
  )
  const hide = async (c: Channel) => {
    try {
      await setChannelHidden(c.key, !c.hidden)
      setChannels((all) => all.map((x) => (x.key === c.key ? { ...x, hidden: !c.hidden } : x)))
    } catch (e) {
      onError(e)
    }
  }
  const hideGroup = async (source: number, group: string, hidden: boolean) => {
    try {
      await setGroupHidden(source, group, hidden)
      setChannels((all) => all.map((x) => (x.source === source && x.group === group ? { ...x, group_hidden: hidden } : x)))
    } catch (e) {
      onError(e)
    }
  }

  const watch = (key: string) => setWatching(key)
  const closePlayer = useCallback(() => {
    setWatching(undefined)
    if (fromHome.current && onDone) {
      fromHome.current = false
      return onDone()
    }
    load().catch(() => undefined)
  }, [load, onDone])

  if (sources === undefined) return <main className="tv-page" />
  const group = groups.find(([id]) => id === prefs.group)?.[1]
  const latest = sources.reduce<number | null>((n, s) => (s.refreshed && (!n || s.refreshed > n) ? s.refreshed : n), null)

  return (
    <main className="tv-page">
      <nav className="chips bar" data-nav aria-label={t('TV')}>
        <button data-choose className={mode === 'live' ? 'on' : ''} aria-pressed={mode === 'live'} onClick={() => setMode('live')}>{t('Live')}</button>
        <button data-choose className={mode === 'guide' ? 'on' : ''} aria-pressed={mode === 'guide'} onClick={() => setMode('guide')}>{t('Guide')}</button>
        <span className="gap" />
        <small className="muted" role="status">
          {progress || (latest ? t('Updated at {0}', new Date(latest * 1000).toLocaleString(locale, { dateStyle: 'short', timeStyle: 'short' })) : '')}
        </small>
        <Button size="s" variant="subtle" icon="eye" aria-pressed={showHidden} onClick={() => setShowHidden(!showHidden)}>{showHidden ? t('Hide hidden') : t('Show hidden')}</Button>
        <Button size="s" variant="subtle" icon="refresh" busy={refreshing} disabled={sources.length === 0} onClick={() => refresh(null, false)}>{t('Refresh')}</Button>
        <Button size="s" variant="subtle" icon="settings" onClick={() => setManaging(true)}>{t('Lists')}</Button>
      </nav>

      {sources.some((s) => s.error) && (
        <p className="notice error">{sources.filter((s) => s.error).map((s) => `${s.name}: ${s.error}`).join(' · ')}</p>
      )}

      {sources.length === 0 ? (
        <section className="tv-empty">
          <h2>{t('Watch your IPTV lists here')}</h2>
          <p className="muted">{t('Add an M3U list or an Xtream Codes account. The launcher brings no channels of its own.')}</p>
          <Button variant="primary" icon="add" onClick={() => setManaging(true)}>{t('Add list')}</Button>
        </section>
      ) : mode === 'guide' ? (
        <TvGuide channels={visible} now={now} onPlay={watch} />
      ) : (
        <div className="tv-live">
          <aside className="tv-groups" data-nav aria-label={t('Groups')}>
            {([['all', t('All channels'), shown(channels, showHidden).length], ['favorites', t('Favorites'), channels.filter((c) => c.favorite).length], ['recent', t('Recent'), history.length]] as const).map(([id, name, count]) => (
              <button key={id} data-choose className={prefs.group === id ? 'on' : ''} aria-pressed={prefs.group === id} onClick={() => onPrefs({ group: id })}>
                <span>{name}</span><small>{count}</small>
              </button>
            ))}
            <hr />
            {groups.filter(([, g]) => showHidden || !g.hidden).map(([id, g]) => (
              <button key={id} data-choose className={[prefs.group === id && 'on', g.hidden && 'hidden'].filter(Boolean).join(' ')} aria-pressed={prefs.group === id} onClick={() => onPrefs({ group: id })}>
                <span>{g.group || t('No group')}{many && <small className="muted"> · {sourceName(g.source)}</small>}</span>
                <small>{g.count}</small>
              </button>
            ))}
          </aside>
          <section key={prefs.group} className="tv-channels" aria-label={t('Channels')}>
            {group && (
              <div className="tv-group-head">
                <h2>{group.group || t('No group')}</h2>
                <Button size="s" variant="subtle" icon={group.hidden ? 'eye' : 'hide'} onClick={() => hideGroup(group.source, group.group, !group.hidden)}>
                  {group.hidden ? t('Show group') : t('Hide group')}
                </Button>
              </div>
            )}
            {found.length > 0 && (
              <div className="tv-found" data-nav>
                <h3>{t('Programs')}</h3>
                {found.map(([key, s]) => {
                  const c = channels.find((x) => x.key === key)
                  return c && (
                    <button key={`${key}${s.start}`} onClick={() => watch(key)}>
                      <strong>{s.title}</strong>
                      <span className="muted">{c.name} · {clock(s.start)}–{clock(s.stop)}</span>
                    </button>
                  )
                })}
              </div>
            )}
            <div className="tv-list" data-nav>
              {visible.map((c) => (
                <div key={c.key} className="tv-row-wrap">
                  <ChannelRow channel={c} shows={shows[c.key]} now={now} onPlay={() => watch(c.key)} onFavorite={() => favorite(c)} />
                  <button className="tv-hide" title={c.hidden ? t('Show channel') : t('Hide channel')} aria-label={c.hidden ? t('Show channel') : t('Hide channel')} onClick={() => hide(c)}>
                    {c.hidden ? t('Show') : t('Hide')}
                  </button>
                </div>
              ))}
              {visible.length === 0 && <p className="empty">{prefs.group === 'favorites' ? t('No favorite channels yet. Use the star next to a channel.') : t('Nothing found.')}</p>}
            </div>
          </section>
        </div>
      )}

      {managing && (
        <TvSources
          sources={sources}
          prefs={prefs}
          refreshing={refreshing}
          onPrefs={onPrefs}
          onSaved={(id) => {
            load().then(({ list }) => {
              if (list.some((s) => s.id === id)) refresh(id, false)
            }, onError)
          }}
          onRefresh={(id) => refresh(id, false)}
          onClose={() => setManaging(false)}
          onError={onError}
        />
      )}
      {watching && (
        <TvPlayer
          channels={visible.some((c) => c.key === watching) ? visible : shown(channels)}
          groups={playerGroups}
          group={prefs.group}
          start={watching}
          shows={shows}
          prefs={prefs}
          onPrefs={onPrefs}
          onFavorite={favorite}
          onClose={closePlayer}
          onError={onError}
        />
      )}
    </main>
  )
}
