import { locale, t } from './i18n.ts'
// Library rules that do not depend on the screen: copies, sections and files dropped on the window.
import type { Item, Source } from './data'

/** Arrived recently: counts for a month. */
const NEW = 30 * 24 * 60 * 60
const MOST = 30

/** Collections that build themselves, each in its own order. */
export const AUTO = {
  last: (items: Item[]) => items.filter((i) => i.last).sort((a, b) => (b.last ?? 0) - (a.last ?? 0)).slice(0, MOST),
  most: (items: Item[]) => items.filter((i) => i.seconds).sort((a, b) => (b.seconds ?? 0) - (a.seconds ?? 0)).slice(0, MOST),
  new: (items: Item[], now = Date.now() / 1000) => items.filter((i) => (i.added ?? 0) > now - NEW).sort((a, b) => (b.added ?? 0) - (a.added ?? 0)),
}
export type Auto = keyof typeof AUTO
export const isAuto = (filter: unknown): filter is Auto => typeof filter === 'string' && Object.hasOwn(AUTO, filter)

export type Section = 'home' | 'all' | Source | 'tv' | 'stats'

/** Sections that are a screen of their own, not a grid of games. */
export const isPage = (s: Section) => s === 'home' || s === 'stats' || s === 'tv'

/** Merges copies into the main item. A copy without its main stays on its own. */
export function joinCopies(items: Item[], links: Record<string, string>): Item[] {
  const ids = new Set(items.map((i) => i.id))
  const copies = new Map<string, Item[]>()
  const alone = items.filter((i) => {
    const main = links[i.id]
    if (!main || !ids.has(main)) return true
    copies.set(main, [...(copies.get(main) ?? []), i])
    return false
  })
  return alone.map((i) => {
    const mine = copies.get(i.id)
    if (!mine) return i
    const all = [i, ...mine]
    return {
      ...i,
      copies: mine,
      gone: i.missing,
      cover: i.cover ?? mine.find((c) => c.cover)?.cover,
      missing: all.every((c) => c.missing),
      running: all.some((c) => c.running),
      added: Math.max(...all.map((c) => c.added ?? 0)) || undefined,
      last: Math.max(...all.map((c) => c.last ?? 0)) || undefined,
      seconds: all.reduce((n, c) => n + (c.seconds ?? 0), 0) || undefined,
    }
  })
}

/** Marks the games that were asked to open, in whichever copy. One already running does not need it. */
export const markStarting = (items: Item[], starting: ReadonlySet<string>): Item[] =>
  starting.size === 0 ? items : items.map((i) => (!i.running && [i, ...(i.copies ?? [])].some((c) => starting.has(c.id)) ? { ...i, starting: true } : i))

/** What to open in an item: itself or, if it left the PC, the first installed copy. */
export const launchable = (item: Item): Item => (item.gone && item.copies?.find((c) => !c.missing)) || item

/** Only letters and digits, to compare names from different stores. */
export const squash = (name: string) => name.toLowerCase().normalize('NFD').replace(/[^a-z0-9]/g, '')

/** Sections in the chosen order; new ones go at the end, before the stats. */
export function orderSections(available: Section[], saved: Section[], hidden: Section[]): Section[] {
  const known = saved.filter((s) => available.includes(s))
  const fresh = available.filter((s) => !known.includes(s))
  const at = known.indexOf('stats')
  const all = at < 0 || fresh.includes('stats') ? [...known, ...fresh] : [...known.slice(0, at), ...fresh, ...known.slice(at)]
  return all.filter((s) => s === 'all' || !hidden.includes(s))
}

/** Moves an element to another's position. */
export function moveTo<T>(list: T[], from: T, to: T): T[] {
  const target = list.indexOf(to)
  const rest = list.filter((x) => x !== from)
  return [...rest.slice(0, target), from, ...rest.slice(target)]
}

/** An item's neighbors, the most likely to come next. */
export const around = (list: Item[], at: number) => [1, -1, 2].flatMap((n) => list[at + n] ?? [])

export type Group = 'none' | 'status' | 'source' | 'genre' | 'series' | 'year'

/** Series name: the title without subtitle or number. "God of War Ragnarök" cannot be guessed, and that is fine. */
export function seriesOf(name: string): string {
  const base = name.split(/:| - | – /)[0]
  return base.replace(/[™®©]/g, '').replace(/\s+(\d+|[IVX]+)$/, '').trim()
}

/** Groups in the order they should appear. A game with two genres goes in both. */
export function groupItems(items: Item[], group: Group, labels: { source: (i: Item) => string; status: Record<string, string> }): [string, Item[]][] {
  if (group === 'none') return [['', items]]
  const size = new Map<string, number>()
  if (group === 'series') items.forEach((i) => size.set(seriesOf(i.name), (size.get(seriesOf(i.name)) ?? 0) + 1))
  const rest = { status: t('No status'), source: '', genre: t('Unknown genre'), series: t('Other games'), year: t('Unknown year') }[group]
  const keys = (i: Item): string[] => {
    if (group === 'status') return i.status ? [labels.status[i.status]] : []
    if (group === 'source') return [labels.source(i)]
    if (group === 'genre') return i.genres ?? []
    if (group === 'year') return i.year ? [String(i.year)] : []
    return (size.get(seriesOf(i.name)) ?? 0) > 1 ? [seriesOf(i.name)] : []
  }
  const groups = new Map<string, Item[]>()
  for (const i of items) {
    const mine = keys(i)
    for (const key of mine.length > 0 ? mine : [rest]) groups.set(key, [...(groups.get(key) ?? []), i])
  }
  const statuses = Object.values(labels.status)
  return [...groups].sort(([a], [b]) => {
    if (a === rest || b === rest) return Number(a === rest) - Number(b === rest)
    if (group === 'year') return Number(b) - Number(a)
    if (group === 'status') return statuses.indexOf(a) - statuses.indexOf(b)
    return a.localeCompare(b, locale)
  })
}

/** Library games similar to this one: same series, developer or shared genres. */
export function related(item: Item, items: Item[]): Item[] {
  const score = (o: Item) => {
    const genres = (o.genres ?? []).filter((g) => item.genres?.includes(g)).length
    const maker = o.developers?.some((d) => item.developers?.includes(d)) ? 3 : 0
    return (seriesOf(o.name) === seriesOf(item.name) ? 6 : 0) + maker + (genres > 1 ? genres : 0)
  }
  return items
    .filter((o) => o.id !== item.id && squash(o.name) !== squash(item.name))
    .map((o) => ({ o, n: score(o) }))
    .filter(({ n }) => n > 0)
    .sort((a, b) => b.n - a.n || a.o.name.localeCompare(b.o.name))
    .slice(0, 8)
    .map(({ o }) => o)
}

const LAUNCHABLE = /\.(exe|lnk|bat|cmd|url)$/i
// Elsewhere, what makes a program is the permission, which the core checks.
const ANY_FILE = /Linux|Macintosh/.test(globalThis.navigator?.userAgent ?? '')
export const droppedPrograms = (paths: string[]) => paths.filter((p) => ANY_FILE || LAUNCHABLE.test(p))
