import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { tvGuide, type Channel, type Show, type Shows, clock } from './tvApi'
import { locale, t } from './i18n'

const ROW = 64
const HEAD = 36
const NAMES = 220
/** Pixels per minute: three hours fill about a screen. */
const PER_MINUTE = 5
const SPAN = 24 * 3600
/** Rows drawn beyond the visible ones, so scrolling does not show gaps. */
const EXTRA = 6

/** Guide grid: channels down, time across. Only the visible rows are drawn and asked for. */
export default function TvGuide({ channels, now, onPlay }: { channels: Channel[]; now: number; onPlay: (key: string) => void }) {
  const box = useRef<HTMLDivElement>(null)
  const start = useMemo(() => Math.floor((now - 1800) / 1800) * 1800, [now])
  const [view, setView] = useState({ top: 0, height: 800 })
  const [cache, setCache] = useState<Shows>({})
  const asked = useRef(new Set<string>())
  const [picked, setPicked] = useState<{ channel: Channel; show: Show }>()
  const x = (at: number) => ((at - start) / 60) * PER_MINUTE

  // A new period, or channels from a refresh: asks again.
  useEffect(() => {
    asked.current.clear()
    setCache({})
  }, [start, channels])

  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    el.scrollLeft = Math.max(0, x(now) - 30 * PER_MINUTE)
    const update = () => setView({ top: el.scrollTop, height: el.clientHeight })
    update()
    el.addEventListener('scroll', update, { passive: true })
    window.addEventListener('resize', update)
    return () => {
      el.removeEventListener('scroll', update)
      window.removeEventListener('resize', update)
    }
    // Only on opening: later, the person's scroll stays.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const first = Math.max(0, Math.floor(view.top / ROW) - EXTRA)
  const last = Math.min(channels.length, Math.ceil((view.top + view.height) / ROW) + EXTRA)
  const visible = channels.slice(first, last)

  useEffect(() => {
    const missing = visible.map((c) => c.key).filter((k) => !asked.current.has(k))
    if (missing.length === 0) return
    const timer = setTimeout(() => {
      missing.forEach((k) => asked.current.add(k))
      tvGuide(missing, start, start + SPAN).then(
        (found) => setCache((old) => ({ ...old, ...Object.fromEntries(missing.map((k) => [k, found[k] ?? []])) })),
        () => missing.forEach((k) => asked.current.delete(k)),
      )
    }, 60)
    return () => clearTimeout(timer)
  }, [visible, start])

  const hours = Array.from({ length: SPAN / 1800 }, (_, i) => start + i * 1800)
  const width = x(start + SPAN)

  return (
    <div className="tv-guide-wrap">
      <div className="tv-guide" ref={box} style={{ scrollPadding: `${HEAD}px 0 0 ${NAMES}px` }}>
        <div className="tv-guide-inner" style={{ width: NAMES + width, height: HEAD + channels.length * ROW }}>
          <div className="tv-ruler" style={{ height: HEAD }}>
            <div className="tv-corner" style={{ width: NAMES }}>{new Date(now * 1000).toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })}</div>
            {hours.map((h) => (
              <span key={h} style={{ left: NAMES + x(h) }}>{clock(h)}</span>
            ))}
          </div>
          <div className="tv-now-line" style={{ left: NAMES + x(now), top: 0, height: HEAD + channels.length * ROW }} />
          <div data-nav>
            {visible.map((c, i) => (
              <div key={c.key} className="tv-guide-row" style={{ top: HEAD + (first + i) * ROW, height: ROW }}>
                <button className="tv-guide-name" style={{ width: NAMES }} onClick={() => onPlay(c.key)}>
                  {c.number !== null && <span className="tv-number">{c.number}</span>}
                  {c.logo && <img className="tv-logo" src={c.logo} alt="" loading="lazy" />}
                  <span>{c.name}</span>
                </button>
                {(cache[c.key] ?? []).map((s) => {
                  const left = Math.max(0, x(s.start))
                  const right = Math.min(width, x(s.stop))
                  if (right <= left) return null
                  const live = s.start <= now && s.stop > now
                  const past = s.stop <= now
                  return (
                    <button
                      key={s.start}
                      className={live ? 'tv-show live' : past ? 'tv-show past' : 'tv-show'}
                      style={{ left: NAMES + left, width: right - left }}
                      title={`${clock(s.start)}–${clock(s.stop)} ${s.title}`}
                      onClick={() => (live ? onPlay(c.key) : setPicked({ channel: c, show: s }))}
                      onFocus={() => setPicked({ channel: c, show: s })}
                    >
                      <strong>{s.title}</strong>
                      <small>{clock(s.start)}–{clock(s.stop)}</small>
                    </button>
                  )
                })}
                {cache[c.key]?.length === 0 && <span className="tv-no-guide muted" style={{ left: NAMES + 12 }}>{t('No guide for this channel.')}</span>}
              </div>
            ))}
          </div>
        </div>
      </div>
      {picked && (
        <footer className="tv-guide-detail">
          <strong>{picked.show.title}</strong>
          <span className="muted">
            {picked.channel.name} · {new Date(picked.show.start * 1000).toLocaleDateString(locale, { weekday: 'short', day: 'numeric' })} {clock(picked.show.start)}–{clock(picked.show.stop)}
          </span>
          {picked.show.description && <p>{picked.show.description}</p>}
        </footer>
      )}
    </div>
  )
}
