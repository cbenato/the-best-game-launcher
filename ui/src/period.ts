import { locale, t } from './i18n.ts'
import type { Session } from './api'

export type Period = 'week' | 'month' | 'year' | 'all'

export interface Span {
  from: Date
  /** Exclusive. */
  to: Date
  label: string
}

const day = (d: Date, n = 0) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n)
const short = (d: Date) => d.toLocaleDateString(locale, { day: 'numeric', month: 'short' })
const start = (s: Session) => new Date(s.started * 1000)

/** The period `offset` times before the current one (0 is the current). The week starts on Monday. */
export function span(period: Period, offset: number, sessions: Session[], now = new Date()): Span {
  const year = now.getFullYear()
  if (period === 'week') {
    const from = day(now, -((now.getDay() + 6) % 7) - offset * 7)
    return { from, to: day(from, 7), label: t('{0} to {1}', short(from), short(day(from, 6))) }
  }
  if (period === 'month') {
    const from = new Date(year, now.getMonth() - offset, 1)
    const to = new Date(from.getFullYear(), from.getMonth() + 1, 1)
    return { from, to, label: from.toLocaleDateString(locale, { month: 'long', year: 'numeric' }) }
  }
  if (period === 'year') return { from: new Date(year - offset, 0, 1), to: new Date(year - offset + 1, 0, 1), label: `${year - offset}` }
  const first = sessions.reduce((a, s) => Math.min(a, start(s).getFullYear()), year)
  return { from: new Date(first, 0, 1), to: new Date(year + 1, 0, 1), label: t('All time') }
}

export interface Bar {
  label: string
  title: string
  seconds: number
}

/** Splits the period into bars: days, months or years. */
function buckets(period: Period, { from, to }: Span): { from: Date; label: string; title: string }[] {
  const all = []
  for (let d = from; d < to; ) {
    if (period === 'week') all.push({ from: d, label: d.toLocaleDateString(locale, { weekday: 'short' }).replace('.', ''), title: short(d) })
    if (period === 'month') all.push({ from: d, label: String(d.getDate()), title: short(d) })
    if (period === 'year') all.push({ from: d, label: d.toLocaleDateString(locale, { month: 'short' }).replace('.', ''), title: d.toLocaleDateString(locale, { month: 'long' }) })
    if (period === 'all') all.push({ from: d, label: String(d.getFullYear()), title: String(d.getFullYear()) })
    if (period === 'year') d = new Date(d.getFullYear(), d.getMonth() + 1, 1)
    else if (period === 'all') d = new Date(d.getFullYear() + 1, 0, 1)
    else d = day(d, 1)
  }
  return all
}

/** A year's highlights, for the year in review. */
export function recap(sessions: Session[], year: number) {
  const mine = summarize(sessions, 'year', { from: new Date(year, 0, 1), to: new Date(year + 1, 0, 1), label: '' })
  const days = [...new Set(mine.sessions.map((s) => day(start(s)).getTime()))].sort((a, b) => a - b)
  let streak = 0
  let run = 0
  days.forEach((d, n) => {
    run = n > 0 && day(new Date(days[n - 1]), 1).getTime() === d ? run + 1 : 1
    streak = Math.max(streak, run)
  })
  const month = mine.bars.reduce((a, b) => (b.seconds > a.seconds ? b : a))
  const longest = mine.sessions.reduce<Session | undefined>((a, b) => (b.seconds > (a?.seconds ?? 0) ? b : a), undefined)
  return {
    seconds: mine.seconds,
    sessions: mine.sessions.length,
    days: mine.days,
    games: mine.games.length,
    top: mine.games.slice(0, 5),
    longest,
    streak,
    month: month.seconds > 0 ? { name: month.title, seconds: month.seconds } : undefined,
  }
}

/** Period summary. Each session counts on the day it started. */
export function summarize(sessions: Session[], period: Period, range: Span) {
  const inside = sessions.filter((s) => start(s) >= range.from && start(s) < range.to)
  const parts = buckets(period, range)
  const bars: Bar[] = parts.map(({ label, title }) => ({ label, title, seconds: 0 }))
  const games = new Map<string, { id: string; seconds: number; sessions: number }>()
  for (const s of inside) {
    bars[parts.findLastIndex((b) => b.from <= start(s))].seconds += s.seconds
    const game = games.get(s.item_id) ?? { id: s.item_id, seconds: 0, sessions: 0 }
    games.set(s.item_id, { ...game, seconds: game.seconds + s.seconds, sessions: game.sessions + 1 })
  }
  return {
    sessions: inside,
    seconds: inside.reduce((n, s) => n + s.seconds, 0),
    days: new Set(inside.map((s) => start(s).toDateString())).size,
    bars,
    games: [...games.values()].sort((a, b) => b.seconds - a.seconds || b.sessions - a.sessions),
  }
}
