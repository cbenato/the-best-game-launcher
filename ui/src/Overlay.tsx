import { useCallback, useEffect, useRef, useState } from 'react'
import { loadLibrary, resumeGame } from './api'
import Button from './Button'
import Bar from './Bar'
import Glyph from './Glyph'
import type { Item } from './data'
import { duration } from './format'
import { locale, t } from './i18n'
import { startNavigation } from './nav'
import {
  closeFromOverlay, mediaAction, mediaArt, mediaSeek, musicConnect, musicPlay, musicPlaylists, onOverlay, openLauncher, overlayInfo, setVolume, takeScreenshot,
  type OverlayInfo, type Playlists,
} from './overlayApi'

const EVERY = 1000
const VOLUME_STEP = 5
/** 75 → 1:15. */
const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`
const EMPTY: Playlists = { connected: false, items: [] }

/** The window over the game: only exists while one is open, and stays hidden until the Home button. */
export default function Overlay() {
  const [info, setInfo] = useState<OverlayInfo>()
  const [shown, setShown] = useState(false)
  const [item, setItem] = useState<Item>()
  const [art, setArt] = useState<string>()
  const [lists, setLists] = useState<Playlists>(EMPTY)
  const [loading, setLoading] = useState(false)
  const [closing, setClosing] = useState(false)
  const [message, setMessage] = useState('')
  const first = useRef<HTMLButtonElement>(null)
  const fail = useCallback((e: unknown) => setMessage(String(e)), [])

  const refresh = useCallback(() => overlayInfo().then((now) => {
    setInfo(now)
    setShown(now.shown)
  }, fail), [fail])
  // The window may have been asked for before this screen was ready.
  useEffect(() => void refresh(), [refresh])
  useEffect(() => onOverlay((now) => {
    setShown(now)
    if (now) refresh()
  }), [refresh])

  const id = info?.id
  const back = useCallback(() => {
    if (id) resumeGame([id]).catch(fail)
  }, [id, fail])
  const latest = useRef(back)
  useEffect(() => {
    latest.current = back
  }, [back])
  useEffect(() => {
    const nothing = () => undefined
    return startNavigation({
      back: () => latest.current(), section: nothing, toggleFullscreen: nothing, hide: nothing, menu: nothing, details: nothing,
      favorite: nothing, random: nothing, palette: nothing, search: nothing, type: nothing,
    })
  }, [])

  useEffect(() => {
    if (!shown) return
    const timer = setInterval(refresh, EVERY)
    return () => clearInterval(timer)
  }, [shown, refresh])

  useEffect(() => {
    if (!shown) return
    let current = true
    first.current?.focus()
    loadLibrary(false).then(({ items }) => {
      if (current) setItem(id ? items.flatMap((i) => [i, ...(i.copies ?? [])]).find((i) => i.id === id) : items[0])
    }, fail)
    // The stored list at once; then, for a connected account, the current one.
    musicPlaylists(false).then((stored) => {
      if (!current) return
      setLists(stored)
      if (stored.connected) musicPlaylists(true).then((now) => current && setLists(now), () => undefined)
    }, fail)
    return () => {
      current = false
      setMessage('')
    }
  }, [shown, id, fail])

  const media = info?.media
  const song = media ? `${media.app}\n${media.title}\n${media.artist}` : ''
  useEffect(() => {
    if (!song || !shown) return
    let url: string | undefined
    let current = true
    mediaArt().then((found) => {
      url = found
      if (current) setArt(found)
      else if (found) URL.revokeObjectURL(found)
    }, () => undefined)
    return () => {
      current = false
      setArt(undefined)
      if (url) URL.revokeObjectURL(url)
    }
  }, [song, shown])

  if (!shown || !info) return null
  const control = (action: Parameters<typeof mediaAction>[0]) => mediaAction(action).then(refresh, fail)
  const volume = info.volume
  const change = (level: number, muted = false) => setVolume(Math.max(0, Math.min(100, level)), muted).then(refresh, fail)
  // The player takes a moment to tell its new position.
  const seek = (position: number) => mediaSeek(position).then(() => new Promise((r) => setTimeout(r, 400))).then(refresh, fail)
  const connect = () => {
    setLoading(true)
    musicConnect().then((now) => {
      if (now.connected) setLists(now)
    }, fail).finally(() => setLoading(false))
  }
  const suggest = () => {
    setLoading(true)
    musicPlaylists(true).then(setLists, fail).finally(() => setLoading(false))
  }
  const name = item?.name ?? ''
  const seconds = Math.max(0, Date.now() / 1000 - info.started)
  const { cpu, gpu, memory } = info.load
  const meters = ([['CPU', cpu], ['GPU', gpu], [t('Memory'), memory]] as const).filter(([, v]) => v !== null)

  return (
    <main className="overlay">
      <header>
        <div>
          <h1>{name}</h1>
          <p className="muted">{t('Open for {0}', duration(seconds))}</p>
        </div>
        <div className="overlay-facts">
          {meters.map(([label, value]) => <span key={label}>{label} <b>{value}%</b></span>)}
          {info.battery && <span>{info.battery[1] ? t('Controller charging') : t('Controller')} <b>{info.battery[0]}%</b></span>}
          <time>{new Date().toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })}</time>
        </div>
      </header>

      <div className="overlay-body">
        <nav className="overlay-panel overlay-actions" data-nav>
          {item?.cover && <img src={item.cover} alt="" />}
          <Button ref={first} size="l" variant="primary" onClick={back}><Glyph name="play" />{t('Back to the game')}</Button>
          <Button size="l" onClick={() => openLauncher().catch(fail)}><Glyph name="grid" />{t('Open the launcher')}</Button>
          <Button size="l" disabled={!id} onClick={() => id && openLauncher(id).catch(fail)}><Glyph name="trophy" />{t('Achievements, notes and manual')}</Button>
          <Button size="l" onClick={() => takeScreenshot(name).then((path) => setMessage(t('Screenshot saved to {0}', path)), fail)}><Glyph name="camera" />{t('Take a screenshot')}</Button>
          <Button size="l" variant="danger" busy={closing} disabled={!id} onClick={() => {
            if (!id) return
            setClosing(true)
            closeFromOverlay(id).catch(fail).finally(() => setClosing(false))
          }}>{!closing && <Glyph name="close" />}{t('Close game')}</Button>
        </nav>

        <section className="overlay-panel overlay-music" aria-label={t('Music')}>
          <div className="now-playing">
            {art ? <img src={art} alt="" /> : <i className="plain-art" />}
            <div>
              <h2>{media?.title || t('Nothing is playing')}</h2>
              <p className="muted">{media ? media.artist : t('Play something on Spotify, YouTube Music or any other player.')}</p>
              {media && media.length > 0 && (
                <div className="song-time">
                  <small>{clock(media.position)}</small>
                  <Bar key={song} label={t('Song position')} max={media.length} value={media.position} text={clock} disabled={!media.seek} onSet={seek} />
                  <small>{clock(media.length)}</small>
                </div>
              )}
            </div>
          </div>
          <div className="player" data-nav>
            <button type="button" aria-label={t('Previous song')} disabled={!media?.previous} onClick={() => control('previous')}><Glyph name="previous" /></button>
            <button type="button" className="main" aria-label={media?.playing ? t('Pause') : t('Play#music')} disabled={!media} onClick={() => control('toggle')}><Glyph name={media?.playing ? 'pause' : 'play'} /></button>
            <button type="button" aria-label={t('Next song')} disabled={!media?.next} onClick={() => control('next')}><Glyph name="next" /></button>
          </div>
          {volume && (
            <div className="overlay-volume" data-nav>
              <button type="button" aria-label={volume[1] ? t('Unmute') : t('Mute')} aria-pressed={volume[1]} onClick={() => change(volume[0], !volume[1])}><Glyph name={volume[1] ? 'muted' : 'volume'} /></button>
              <button type="button" aria-label={t('Lower the volume')} onClick={() => change(volume[0] - VOLUME_STEP)}><Glyph name="minus" /></button>
              <Bar live label={t('Volume')} max={100} value={volume[1] ? 0 : volume[0]} text={(v) => `${v}%`} onSet={(level) => change(level)} />
              <button type="button" aria-label={t('Raise the volume')} onClick={() => change(volume[0] + VOLUME_STEP)}><Glyph name="add" /></button>
              <b>{volume[1] ? t('Muted') : `${volume[0]}%`}</b>
            </div>
          )}
          <h3>{lists.connected ? t('Recent playlists on YouTube Music') : 'YouTube Music'}</h3>
          {lists.items.length > 0 && (
            <div className="overlay-lists" data-nav>
              {lists.items.map((p) => (
                <button key={p.id} type="button" onClick={() => musicPlay(p.id).then(() => setMessage(t('Opening {0}…', p.title)), fail)}>
                  {p.image ? <img src={p.image} alt="" referrerPolicy="no-referrer" /> : <i className="plain-art" />}
                  <span className="go"><Glyph name="play" /></span>
                  <b>{p.title}</b>
                  <small className="muted">{p.detail}</small>
                </button>
              ))}
            </div>
          )}
          {!lists.connected && (
            <div className="actions" data-nav>
              <Button icon="link" busy={loading} onClick={connect}>{t('Connect an account')}</Button>
              {lists.items.length === 0 && <Button variant="subtle" busy={loading} onClick={suggest}>{t('Use without an account')}</Button>}
            </div>
          )}
        </section>
      </div>

      <footer>
        <p role="status">{message}</p>
        <p className="muted">{t('Press Home or Windows + 1 again to open the launcher.')}</p>
      </footer>
    </main>
  )
}
