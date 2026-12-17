import { useCallback, useEffect, useRef, useState } from 'react'
import Button from './Button'
import { grabPad, type PadInput } from './nav'
import { after, closeTv, getStreamInfo, getTracks, onNow, onPlayer, placeVideo, playChannel, setPlayer, type Channel, type PlayerEvent, type Shows, type Track, clock } from './tvApi'
import type { TvPrefs } from './prefs'
import ChannelRow from './ChannelRow'
import { t } from './i18n'

/** How long the channel banner stays after a switch. */
const BANNER = 5000
/** Wait for the next digit of a channel number. */
const DIGITS = 1500

type Panel = 'none' | 'list' | 'groups' | 'info' | 'tracks'

/** A group of channels as the player lists it. */
export interface PlayerGroup {
  id: string
  name: string
  channels: Channel[]
}

/**
 * Full-window player. The video is drawn by the core below the page; this screen only draws
 * what goes on top: channel banner, channel list, information and tracks.
 */
export default function TvPlayer({ channels: opened, groups, group, start, shows, prefs, onPrefs, onFavorite, onClose, onError }: {
  /** Channels in the order on screen: up and down follow it. */
  channels: Channel[]
  groups: PlayerGroup[]
  /** Group the person was in when opening the player. */
  group: string
  start: string
  shows: Shows
  prefs: TvPrefs
  onPrefs: (change: Partial<TvPrefs>) => void
  onFavorite: (c: Channel) => void
  onClose: () => void
  onError: (e: unknown) => void
}) {
  const [key, setKey] = useState(start)
  const previous = useRef<string>(undefined)
  const [state, setState] = useState<PlayerEvent>()
  const [panel, setPanel] = useState<Panel>('none')
  const [banner, setBanner] = useState(true)
  const [digits, setDigits] = useState('')
  const [info, setInfo] = useState<[string, string][]>([])
  const [tracks, setTracks] = useState<Track[]>([])
  const [muted, setMuted] = useState(false)
  const [now, setNow] = useState(() => Date.now() / 1000)
  const volume = prefs.volume
  // Group chosen while watching: from then on, up and down follow it.
  const [chosen, setChosen] = useState<string>()
  const channels = (chosen !== undefined && groups.find((g) => g.id === chosen)?.channels) || opened
  // Group shown in the panel. Looking around does not change what up and down follow.
  const [browsed, setBrowsed] = useState<string>()
  const listed = (browsed !== undefined && groups.find((g) => g.id === browsed)?.channels) || channels
  // Groups stay beside the channels once the person has gone back to them.
  const [beside, setBeside] = useState(false)
  const channel = channels.find((c) => c.key === key)
  const index = channels.findIndex((c) => c.key === key)

  const tune = useCallback(
    (next: string) => {
      setKey((old) => {
        if (old !== next) previous.current = old
        return next
      })
      setBanner(true)
      setState(undefined)
      onPrefs({ last: next })
      playChannel(next, prefs.buffer, prefs.format, volume).catch((e) => {
        setState({ key: next, state: 'failed', ms: null, attempt: null, error: String(e) })
      })
    },
    // Volume changes while playing go to the player itself, not to the next tune.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [prefs.buffer, prefs.format, onPrefs],
  )

  // Starts on the chosen channel and closes the player when leaving.
  useEffect(() => {
    tune(start)
    document.documentElement.classList.add('watching')
    return () => {
      document.documentElement.classList.remove('watching')
      closeTv().catch(() => undefined)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // The video fills the window and follows its size.
  useEffect(() => {
    const place = () => {
      const r = window.devicePixelRatio || 1
      placeVideo(0, 0, Math.round(window.innerWidth * r), Math.round(window.innerHeight * r), true).catch(() => undefined)
    }
    place()
    // The player is created on the first tune; places it again when it is ready.
    const again = setTimeout(place, 300)
    window.addEventListener('resize', place)
    return () => {
      clearTimeout(again)
      window.removeEventListener('resize', place)
    }
  }, [])

  useEffect(() => {
    const unlisten = onPlayer((e) => {
      if (e.key !== key) return
      setState(e)
      // The first channel creates the video area: places it as soon as it exists.
      if (e.state === 'loading') window.dispatchEvent(new Event('resize'))
      if (e.state === 'playing') setTimeout(() => getStreamInfo().then(setInfo, () => undefined), 1500)
    })
    return () => {
      unlisten.then((stop) => stop())
    }
  }, [key])

  useEffect(() => {
    if (!banner || panel !== 'none') return
    const timer = setTimeout(() => setBanner(false), BANNER)
    return () => clearTimeout(timer)
  }, [banner, key, panel])

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now() / 1000), 30_000)
    return () => clearInterval(timer)
  }, [])

  // Channel number typed with digits: jumps when the person stops typing.
  useEffect(() => {
    if (!digits) return
    const timer = setTimeout(() => {
      const n = Number(digits)
      const found = channels.find((c) => c.number === n) ?? (channels.every((c) => c.number === null) ? channels[n - 1] : undefined)
      if (found) tune(found.key)
      setDigits('')
    }, DIGITS)
    return () => clearTimeout(timer)
  }, [digits, channels, tune])

  const step = useCallback(
    (by: number) => {
      if (channels.length === 0) return
      const at = index < 0 ? 0 : (index + by + channels.length) % channels.length
      tune(channels[at].key)
    },
    [channels, index, tune],
  )
  const last = useCallback(() => previous.current && tune(previous.current), [tune])
  const open = useCallback(async (p: Panel) => {
    setPanel((old) => (old === p ? 'none' : p))
    setBrowsed(undefined)
    setBeside(false)
    if (p === 'info') setInfo(await getStreamInfo().catch(() => []))
    if (p === 'tracks') setTracks(await getTracks().catch(() => []))
  }, [])
  const changeVolume = useCallback(
    (by: number) => {
      const next = Math.max(0, Math.min(130, volume + by))
      onPrefs({ volume: next })
      setPlayer('volume', String(next)).catch(() => undefined)
      setBanner(true)
    },
    [volume, onPrefs],
  )
  const toggleMute = useCallback(() => {
    setMuted((m) => {
      setPlayer('mute', m ? 'no' : 'yes').catch(() => undefined)
      return !m
    })
  }, [])
  const back = useCallback(() => {
    if (panel === 'list' && beside) setPanel('groups')
    else if (panel !== 'none') setPanel('none')
    else onClose()
  }, [panel, beside, onClose])
  const enter = useCallback(
    (id: string) => {
      if (!groups.find((g) => g.id === id)?.channels.length) return
      setBrowsed(id)
      setPanel('list')
    },
    [groups],
  )
  /** Left and right between groups and channels. Returns whether there was something to do. */
  const sideways = useCallback(
    (to: 'left' | 'right') => {
      const el = document.activeElement as HTMLElement | null
      if (panel === 'groups') {
        if (to === 'right' && el?.dataset.group !== undefined) enter(el.dataset.group)
        return true
      }
      // From the star, left goes to its channel first.
      if (panel !== 'list' || to === 'right' || el?.matches('.tv-fav')) return false
      setBrowsed((old) => old ?? chosen ?? group)
      setBeside(true)
      setPanel('groups')
      return true
    },
    [panel, enter, chosen, group],
  )
  const watch = (c: Channel) => {
    if (browsed !== undefined) {
      setChosen(browsed)
      onPrefs({ group: browsed })
    }
    tune(c.key)
    setPanel('none')
  }

  // Keyboard and controller belong to the player while it is open. With a panel open,
  // arrows and confirm move through the panel, like anywhere else in the launcher.
  const handlers = useRef({ step, last, open, back, sideways, changeVolume, toggleMute, panel })
  useEffect(() => {
    handlers.current = { step, last, open, back, sideways, changeVolume, toggleMute, panel }
  })
  useEffect(() => {
    const keydown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return
      const h = handlers.current
      const free = h.panel === 'none'
      const run = (): boolean => {
        switch (e.key) {
          case 'Escape':
          case 'Backspace':
          case 'BrowserBack':
          case 'GoBack':
            h.back()
            return true
          case 'ArrowUp':
          case 'ChannelUp':
          case 'PageUp':
            if (!free && e.key === 'ArrowUp') return false
            h.step(-1)
            return true
          case 'ArrowDown':
          case 'ChannelDown':
          case 'PageDown':
            if (!free && e.key === 'ArrowDown') return false
            h.step(1)
            return true
          case 'ArrowLeft':
            if (!free) return h.sideways('left')
            h.open('list')
            return true
          case 'Enter':
            if (!free) return false
            h.open('list')
            return true
          case 'ArrowRight':
            if (!free) return h.sideways('right')
            h.open('info')
            return true
          case 'i':
          case 'I':
            h.open('info')
            return true
          case 'a':
          case 'A':
          case 't':
          case 'T':
            h.open('tracks')
            return true
          case 'l':
          case 'L':
            h.last()
            return true
          case 'm':
          case 'M':
            h.toggleMute()
            return true
          case '+':
          case '=':
            h.changeVolume(5)
            return true
          case '-':
            h.changeVolume(-5)
            return true
          default:
            if (/^[0-9]$/.test(e.key) && free) {
              setDigits((d) => (d + e.key).slice(-4))
              return true
            }
            return false
        }
      }
      if (run()) {
        e.preventDefault()
        e.stopPropagation()
      }
    }
    // Before the launcher's own keys, which listen on the same window.
    window.addEventListener('keydown', keydown, true)
    grabPad((input: PadInput) => {
      const h = handlers.current
      const free = h.panel === 'none'
      switch (input) {
        case 'b':
          h.back()
          return true
        case 'up':
          if (!free) return false
          h.step(-1)
          return true
        case 'down':
          if (!free) return false
          h.step(1)
          return true
        case 'lb':
          h.step(-1)
          return true
        case 'rb':
          h.step(1)
          return true
        case 'a':
          if (!free) return false
          h.open('list')
          return true
        case 'left':
          if (!free) return h.sideways('left')
          h.open('list')
          return true
        case 'right':
          if (!free) return h.sideways('right')
          h.open('info')
          return true
        case 'x':
          h.last()
          return true
        case 'y':
          h.open('info')
          return true
        case 'view':
          h.open('tracks')
          return true
        default:
          return false
      }
    })
    return () => {
      window.removeEventListener('keydown', keydown, true)
      grabPad(undefined)
    }
  }, [])

  // The list opens on the channel being watched.
  const listRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (panel !== 'list') return
    const el = listRef.current?.querySelector<HTMLElement>('[aria-current="true"]') ?? listRef.current?.querySelector<HTMLElement>('button')
    el?.scrollIntoView({ block: 'center' })
    el?.focus()
  }, [panel, browsed])
  // Going back to the groups lands on the one whose channels were showing.
  useEffect(() => {
    if (panel !== 'groups') return
    const el = document.querySelector<HTMLElement>('.tv-side-groups .on') ?? document.querySelector<HTMLElement>('.tv-side-groups button')
    el?.scrollIntoView({ block: 'center' })
    el?.focus()
  }, [panel])
  useEffect(() => {
    if (panel === 'tracks') document.querySelector<HTMLElement>('.tv-tracks button')?.focus()
  }, [panel])

  const list = shows[key]
  const current = onNow(list, now)
  const next = after(list, now)
  const loading = !state || state.state === 'loading'
  const status =
    state?.state === 'reconnecting' ? t('Reconnecting ({0})…', String(state.attempt ?? 1))
    : state?.state === 'failed' ? t('Could not play this channel.')
    : loading ? t('Loading…')
    : ''

  return (
    <div className={`tv-player${banner || panel !== 'none' || status ? ' chrome' : ''}`} onMouseMove={() => setBanner(true)} onDoubleClick={onClose}>
      {status && (
        <div className="tv-status" role="status">
          {loading && <i className="spinner" aria-hidden="true" />}
          <span>{status}</span>
          {state?.state === 'failed' && (
            <>
              {state.error && <small>{state.error}</small>}
              <Button size="s" onClick={() => tune(key)}>{t('Try again')}</Button>
            </>
          )}
        </div>
      )}
      {digits && <div className="tv-digits" aria-live="polite">{digits}</div>}

      {((banner && panel === 'none') || panel === 'info') && channel && (
        <footer className="tv-banner">
          <div className="tv-banner-top">
            {channel.number !== null && <span className="tv-number">{channel.number}</span>}
            {channel.logo && <img className="tv-logo" src={channel.logo} alt="" />}
            <strong>{channel.name}</strong>
            {channel.favorite && <span className="tv-star" aria-label={t('Favorite')}>★</span>}
            <span className="gap" />
            {muted ? <small>{t('Muted')}</small> : <small>{t('Volume {0}', String(volume))}</small>}
            {state?.ms != null && <small className="muted">{t('opened in {0} s', (state.ms / 1000).toFixed(1))}</small>}
          </div>
          {current ? (
            <div className="tv-now">
              <span>{clock(current.start)}–{clock(current.stop)}</span>
              <strong>{current.title}</strong>
              <progress max={current.stop - current.start} value={now - current.start} />
            </div>
          ) : (
            <div className="tv-now muted">{t('No guide for this channel.')}</div>
          )}
          {next && <div className="tv-next muted">{t('Next: {0} at {1}', next.title, clock(next.start))}</div>}
          {panel === 'info' && (
            <div className="tv-info">
              {current?.description && <p>{current.description}</p>}
              {info.length > 0 && (
                <dl>
                  {info.map(([k, v]) => (
                    <div key={k}><dt>{t(k)}</dt><dd>{v}</dd></div>
                  ))}
                </dl>
              )}
            </div>
          )}
          <div className="tv-keys muted">
            <small>{t('↑↓ channel · ← list · → info · L last channel · A tracks · M mute · Esc back')}</small>
          </div>
        </footer>
      )}

      {(panel === 'groups' || (panel === 'list' && beside)) && (
        <aside className="tv-side tv-side-groups" data-nav={panel === 'groups' ? '' : undefined} aria-label={t('Groups')}>
          {groups.map((g) => (
            <button key={g.id} data-group={g.id} className={browsed === g.id ? 'on' : ''} aria-pressed={browsed === g.id} onFocus={() => panel === 'groups' && setBrowsed(g.id)} onClick={() => enter(g.id)}>
              <span>{g.name}</span><small>{g.channels.length}</small>
            </button>
          ))}
        </aside>
      )}

      {panel === 'list' && (
        <aside className={beside ? 'tv-side tv-side-channels' : 'tv-side'} ref={listRef} data-nav aria-label={t('Channels')}>
          {listed.map((c) => (
            <ChannelRow key={c.key} channel={c} shows={shows[c.key]} now={now} current={c.key === key} onPlay={() => watch(c)} onFavorite={() => onFavorite(c)} />
          ))}
        </aside>
      )}

      {panel === 'tracks' && (
        <aside className="tv-side tv-tracks" data-nav aria-label={t('Audio and subtitles')}>
          <h3>{t('Audio')}</h3>
          {tracks.filter((tr) => tr.kind === 'audio').map((tr) => (
            <button key={`a${tr.id}`} aria-pressed={tr.selected} onClick={() => setPlayer('aid', tr.id).then(() => getTracks().then(setTracks), onError)}>{tr.title || t('Track {0}', tr.id)}</button>
          ))}
          <h3>{t('Subtitles')}</h3>
          <button aria-pressed={!tracks.some((tr) => tr.kind === 'sub' && tr.selected)} onClick={() => setPlayer('sid', 'no').then(() => getTracks().then(setTracks), onError)}>{t('Off')}</button>
          {tracks.filter((tr) => tr.kind === 'sub').map((tr) => (
            <button key={`s${tr.id}`} aria-pressed={tr.selected} onClick={() => setPlayer('sid', tr.id).then(() => getTracks().then(setTracks), onError)}>{tr.title || t('Track {0}', tr.id)}</button>
          ))}
          <h3>{t('Picture')}</h3>
          {([['-1', t('Original')], ['16:9', '16:9'], ['4:3', '4:3']] as const).map(([v, name]) => (
            <button key={v} onClick={() => setPlayer('panscan', '0').then(() => setPlayer('video-aspect-override', v)).catch(onError)}>{name}</button>
          ))}
          <button onClick={() => setPlayer('panscan', '1').catch(onError)}>{t('Fill the screen')}</button>
        </aside>
      )}
    </div>
  )
}
