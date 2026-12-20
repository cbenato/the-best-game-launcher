import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import Button from './Button'
import { SOURCE_LABEL, STATUS_LABEL, type Item, type Status } from './data'
import {
  deleteShortcut, windowReady, fetchCover, fileUrl, getExtensions, getThemeStyle, getUpdate, refreshWishes, runExtension, fetchDetails, install, launchItem, onDropFiles, onOpenPage, removeMissing, loadLibrary, onLaunchStep, onPlayed, onWindows, resumeGame, savePrefs, scanEmulators, setFavorite, setFullscreen, setHidden, setInCollection, setStatus,
  type Collection, type Extension,
} from './api'
import { focusFirstCard, startNavigation, topDialog } from './nav'
import { AUTO, isAuto, isPage, type Auto, droppedPrograms, groupItems, launchable, markStarting, moveTo, orderSections, type Group, type Section } from './library'
import { type SavedView, applyLook, themeCss, type Prefs, type Sort, type TvPrefs } from './prefs'
import { search } from './search'
import Backdrop from './Backdrop'
import BulkBar, { type BulkAction } from './BulkBar'
import ConsoleWizard from './ConsoleWizard'
import Card, { type ItemActions } from './Card'
import EditItem from './EditItem'
import FocusView from './FocusView'
import FoundGames from './FoundGames'
import CoverPicker from './CoverPicker'
import ItemMenu, { itemAt, listenContextMenu, type MenuAt } from './ItemMenu'
import { reveal } from './motion'
import { GamePage, type LibraryProps } from './GameDetails'
import Home from './Home'
import type { IconName } from './Icon'
import { HintLine } from './Hint'
import Keyboard from './Keyboard'
import LaunchStatus from './LaunchStatus'
import MarkForm from './MarkForm'
import Palette, { type Command } from './Palette'
import PowerMenu from './PowerMenu'
import Saver from './Saver'
import SaveView from './SaveView'
import SectionBar from './SectionBar'
import Settings from './Settings'
import Setup, { resumingSetup } from './Setup'
import Guide from './Guide'
import ShortcutForm from './ShortcutForm'
import Stats from './Stats'
import TvPage from './TvPage'
import Wishes, { wishNews } from './Wishes'
import Titlebar from './Titlebar'
import { locale, t } from './i18n'

type Filter = Auto | 'all' | 'favorites' | 'recent' | 'never' | 'missing' | 'app' | 'site' | Exclude<Status, 'playing'> | number

const FILTERS: [Filter, string][] = [
  ['all', t('All#filter')],
  ['favorites', t('Favorites')],
  ['recent', t('Playing now')],
  ['never', t('Never played')],
]
const AUTO_LABEL: Record<Auto, string> = { last: t('Last played'), most: t('Most played'), new: t('Recently added') }
const GROUPS: Record<Group, string> = { none: t('None'), source: t('Store'), status: t('Status'), genre: t('Genre'), series: t('Series'), year: t('Year') }
const next = <T,>(all: T[], now: T) => all[(all.indexOf(now) + 1) % all.length]
const SORTS: Record<Sort, string> = { name: t('Name'), last: t('Last used'), time: t('Time played'), added: t('Date added') }
/** "Playing now" are those marked as Playing and those used in the last two weeks. */
const RECENT = 14 * 24 * 60 * 60
/** Recent games in the top bar, besides the pinned ones. */
const QUICK = 4

const byName = (a: Item, b: Item) => a.name.localeCompare(b.name, locale, { numeric: true })
const ORDER: Record<Sort, (a: Item, b: Item) => number> = {
  name: byName,
  last: (a, b) => (b.last ?? 0) - (a.last ?? 0) || byName(a, b),
  time: (a, b) => (b.seconds ?? 0) - (a.seconds ?? 0) || byName(a, b),
  added: (a, b) => (b.added ?? 0) - (a.added ?? 0) || byName(a, b),
}

/** Time for the first screen's covers to be drawn. While hidden, the window reports no frames. */
const FIRST_PAINT = 120

/** Time for the window to finish resizing. */
const RESIZED = 150

/** On the home screen the bar is one line: only the main sections and tools. The rest stays in the palette (Ctrl+K). */
const HOME_BAR: Section[] = ['home', 'all', 'emulator', 'tv', 'stats']
const HOME_TOOLS: string[] = ['command', 'info', 'settings', 'power', 'exit', 'full']
/** How long a game may take to appear before it can be opened again. Apps and sites are not followed. */
const OPENING = 15_000
const OPENING_APP = 4000
/** The stores and shortcuts, which leave the bar for a row of their own under "Games". */
const STORES_OF = (order: Section[]) => order.filter((s) => !HOME_BAR.includes(s))

export default function App({ saved, fullscreen }: { saved: Prefs; fullscreen: boolean }) {
  const [prefs, setPrefs] = useState(saved)
  const [wanted, setSection] = useState<Section>(saved.section)
  const [console_, setConsole] = useState('all')
  const [filter, setFilter] = useState<Filter>('all')
  const [query, setQuery] = useState('')
  const [library, setItems] = useState<Item[]>([])
  const [collections, setCollections] = useState<Collection[]>([])
  const [loaded, setLoaded] = useState(false)
  /** Everything that can appear, including account games that are not on the PC. */
  const [starting, setStarting] = useState<ReadonlySet<string>>(new Set())
  const everything = useMemo(() => markStarting(library.filter((i) => !i.hidden || prefs.showHidden), starting), [library, prefs.showHidden, starting])
  const items = useMemo(() => everything.filter((i) => !i.owned && !i.hidden), [everything])
  const [errors, setErrors] = useState<string[]>([])
  const [notice, setNotice] = useState<{ text: string; error: boolean; undo?: () => void }>({ text: '', error: false })
  const say = (text: string) => setNotice({ text, error: false })
  const fail = useCallback((e: unknown) => setNotice({ text: String(e), error: true }), [])

  const [icons, setIcons] = useState<Record<string, string>>({})
  const [power, setPower] = useState(false)
  /** Selected items; `undefined` outside bulk editing. */
  const [selected, setSelected] = useState<Set<string>>()
  const [settings, setSettings] = useState(false)
  /** Shortcut being edited: item id, `null` for a new one, `undefined` with the form closed. */
  const [shortcut, setShortcut] = useState<string | null | undefined>(undefined)
  /** Files dropped on the window, one form at a time. */
  const [dropped, setDropped] = useState<string[]>([])
  const [setup, setSetup] = useState(!saved.setup || resumingSetup())
  const [wizard, setWizard] = useState(false)
  const [guide, setGuide] = useState(false)
  const [wishing, setWishing] = useState(false)
  const [extensions, setExtensions] = useState<Extension[]>([])
  const loadExtensions = useCallback(() => getExtensions().then((all) => setExtensions(all.filter((e) => e.enabled && e.event === 'command')), () => undefined), [])
  const [editing, setEditing] = useState<string>()
  const [searching, setSearching] = useState(false)
  const [page, setPage] = useState<string>()
  const [palette, setPalette] = useState(false)
  const [marking, setMarking] = useState<string>()
  const [savingView, setSavingView] = useState(false)
  const [covering, setCovering] = useState<string>()
  const [menu, setMenu] = useState<MenuAt>()
  const [typing, setTyping] = useState<HTMLInputElement>()

  const changePrefs = (change: Partial<Prefs>) => setPrefs((p) => ({ ...p, ...change }))
  const changeTv = useCallback((change: Partial<TvPrefs>) => setPrefs((p) => ({ ...p, tv: { ...p.tv, ...change } })), [])
  useEffect(() => {
    applyLook(prefs.look)
  }, [prefs.look])
  const { pack, contrast } = prefs.look
  useEffect(() => {
    if (!pack || contrast) return
    const style = document.head.appendChild(document.createElement('style'))
    const load = () =>
      getThemeStyle(pack).then(({ css, folder }) => {
        style.textContent = themeCss(css, (name) => fileUrl(`${folder}\\${name}`))
      }, fail)
    load()
    window.addEventListener('theme-changed', load)
    return () => {
      window.removeEventListener('theme-changed', load)
      style.remove()
    }
  }, [pack, contrast, fail])
  useEffect(() => {
    if (prefs === saved) return
    // Waits for the person to stop dragging on the color.
    const timer = setTimeout(() => savePrefs(JSON.stringify(prefs)).catch(fail), 400)
    return () => clearTimeout(timer)
  }, [prefs, saved, fail])

  // The window only appears with the library on screen, or with the notice of what failed.
  const ready = loaded || errors.length > 0
  useEffect(() => {
    if (!ready) return
    if (fullscreen) setFocusCard((n) => n + 1)
    const timer = setTimeout(() => windowReady().catch(() => {}), FIRST_PAINT)
    return () => clearTimeout(timer)
  }, [ready, fullscreen])

  // Only the most recent refresh keeps looking for covers.
  const round = useRef(0)

  const reload = useCallback(async (scan = false) => {
    const lib = await loadLibrary(scan)
    setItems((old) => {
      // A freshly downloaded cover does not vanish while the new list does not know it.
      const covers = new Map(old.map((i) => [i.id, i.cover]))
      return lib.items.map((i) => (i.cover ? i : { ...i, cover: covers.get(i.id) }))
    })
    setCollections(lib.collections)
    setIcons(lib.icons)
    // Without a scan, the last one's notices remain valid.
    if (scan || lib.errors.length > 0) setErrors(lib.errors)
    setLoaded(true)
    return lib.items
  }, [])

  const refresh = useCallback(async (scan = true) => {
    const mine = ++round.current
    const all = await reload(scan)
    // The library is already on screen; missing covers arrive little by little.
    for (const item of all.filter((i) => !i.cover && !i.hidden && !i.missing)) {
      if (mine !== round.current) return
      const cover = await fetchCover(item)
      if (cover) setItems((now) => now.map((i) => (i.id === item.id ? { ...i, cover } : i)))
    }
  }, [reload])

  useEffect(() => {
    // Shows what is already known and looks for news in the background.
    reload()
      .then(scanEmulators)
      .catch(fail)
      .then(() => refresh())
      .catch(fail)
    const off = [
      onPlayed(() => reload().catch(fail)),
      onOpenPage(setPage),
      onDropFiles((paths) => {
        const files = droppedPrograms(paths)
        if (files.length === 0) return fail(t('Drop an .exe, .lnk, .bat, .cmd or .url file'))
        setDropped(files)
        setShortcut(null)
      }),
    ]
    return () => off.forEach((f) => f())
  }, [refresh, reload, fail])

  const told = useRef(prefs.told)
  useEffect(() => {
    loadExtensions()
    // No rush: the library comes first, and without internet nothing appears.
    const timer = setTimeout(async () => {
      const news = await refreshWishes(false).then(wishNews, () => '')
      const { found } = await getUpdate().catch(() => ({ found: null }))
      const update = found && found !== told.current ? t('Version {0} of the launcher is in the installers folder.', found) : ''
      if (found) {
        told.current = found
        changePrefs({ told: found })
      }
      const text = [news, update].filter(Boolean).join(' · ')
      if (text) say(text)
    }, 8000)
    return () => clearTimeout(timer)
  }, [loadExtensions])

  // After requesting an install, looks for the new game whenever the window comes back.
  const installing = useRef(false)
  useEffect(() => {
    const back = () => installing.current && reload(true).catch(fail)
    window.addEventListener('focus', back)
    return () => window.removeEventListener('focus', back)
  }, [reload, fail])

  const [tv, setTv] = useState(fullscreen)
  useEffect(() => {
    document.documentElement.classList.toggle('tv', tv)
  }, [tv])
  /** Being opened now, with the timer that gives up waiting. Outside the state, for clicks that come together. */
  const opening = useRef(new Map<string, number>())
  const settle = useCallback((id: string) => {
    clearTimeout(opening.current.get(id))
    if (opening.current.delete(id)) setStarting(new Set(opening.current.keys()))
  }, [])
  useEffect(() => onLaunchStep((id, step) => {
    if (step === 'running') settle(id)
  }), [settle])
  const lastSurprise = useRef('')

  const updateLibrary = async () => {
    say(t('Refreshing the library…'))
    try {
      await scanEmulators()
      await reload(true)
      say(t('Library refreshed.'))
      await refresh(false)
    } catch (e) {
      fail(e)
    }
  }

  const play = async (chosen: Item, copy?: Item) => {
    const item = copy ?? launchable(chosen)
    const ids = [chosen, ...(chosen.copies ?? [])].map((i) => i.id)
    if (chosen.running) return onWindows ? resumeGame(ids).catch(fail) : say(t('{0} is already running.', chosen.name))
    // Repeated clicks do not open it twice.
    if (ids.some((id) => opening.current.has(id))) return
    opening.current.set(item.id, 0)
    setStarting(new Set(opening.current.keys()))
    say(t('Opening {0}…', item.name))
    try {
      await launchItem(item)
      // It may have appeared while this was on its way.
      const wait = item.kind && item.kind !== 'game' ? OPENING_APP : OPENING
      if (opening.current.has(item.id)) opening.current.set(item.id, window.setTimeout(() => settle(item.id), wait))
      setTimeout(() => say(''), OPENING_APP)
    } catch (e) {
      settle(item.id)
      fail(e)
    }
  }

  const change = async (item: Item, save: Promise<void>, values: Partial<Item>, message = '') => {
    try {
      await save
      setItems((all) => all.map((i) => (i.id === item.id ? { ...i, ...values } : i)))
      say(message)
    } catch (e) {
      fail(e)
    }
  }

  const actions: ItemActions = {
    play: (item) => play(item),
    playFrom: play,
    pin: (item) =>
      changePrefs({ pins: prefs.pins.includes(item.id) ? prefs.pins.filter((p) => p !== item.id) : [...prefs.pins, item.id] }),
    remove: async (item) => {
      try {
        for (const i of [item, ...(item.copies ?? [])]) await removeMissing(i.id)
        setPage(undefined)
        await reload()
        say(t('{0} was removed from the library.', item.name))
      } catch (e) {
        fail(e)
      }
    },
    open: (item) => setPage(item.id),
    mark: (item) => setMarking(item.id),
    cover: (item) => setCovering(item.id),
    install: (item) =>
      install(item.id).then(() => {
        installing.current = true
        say(t('The store will ask you to confirm installing {0}. Once it finishes, it joins your library.', item.name))
      }, fail),
    favorite: (item, favorite) => change(item, setFavorite(item, favorite), { favorite }),
    hide: (item) => {
      setPage(undefined)
      if (item.hidden) return change(item, setHidden(item, false), { hidden: false }, t('{0} is back in the library.', item.name))
      setHidden(item, true)
        .then(() => {
          setItems((all) => all.map((i) => (i.id === item.id ? { ...i, hidden: true } : i)))
          const undo = () => change(item, setHidden(item, false), { hidden: false }, t('{0} is back in the library.', item.name))
          setNotice({ text: t('{0} is hidden. Open Settings to show it again.', item.name), error: false, undo })
        })
        .catch(fail)
    },
    status: (item, status, finished) => change(item, setStatus(item, status, finished), { status: status ?? undefined, finished }),
    edit: (item) => (item.source === 'manual' ? setShortcut(item.id) : setEditing(item.id)),
  }

  /** Applies to all selected items and stores how to undo. */
  const bulk = async (action: BulkAction) => {
    const chosen = everything.filter((i) => selected?.has(i.id))
    const apply = (i: Item, undo: boolean): Promise<void> => {
      if (action.type === 'favorite') return setFavorite(i, undo ? (i.favorite ?? false) : true)
      if (action.type === 'hide') return setHidden(i, !undo)
      if (action.type === 'status') return undo ? setStatus(i, i.status ?? null, i.finished) : setStatus(i, action.status, action.status === 'beaten' ? (i.finished ?? Math.floor(Date.now() / 1000)) : undefined)
      const was = collections.find((c) => c.id === action.id)?.items.includes(i.id) ?? false
      return setInCollection(action.id, i.id, undo ? was : true)
    }
    const run = async (undo: boolean) => {
      try {
        for (const i of chosen) await apply(i, undo)
        await reload()
        const count = chosen.length === 1 ? t('1 game') : t('{0} games', chosen.length)
        setNotice({ text: undo ? t('Undone.') : t('Changed {0}.', count), error: false, undo: undo ? undefined : () => run(true) })
      } catch (e) {
        fail(e)
      }
    }
    await run(false)
    setSelected(new Set())
  }

  /** Fetches the info of those without it, one at a time. */
  const fetchAll = async () => {
    const left = items.filter((i) => !i.genres && i.kind !== 'app' && i.kind !== 'site')
    for (const [n, i] of left.entries()) {
      say(t('Getting game info: {0} of {1}…', n + 1, left.length))
      try {
        await fetchDetails(i.id)
      } catch (e) {
        await reload()
        return fail(e)
      }
    }
    await reload()
    say(t('Game info updated.'))
  }

  // After switching screens with the controller, focus goes to its first game.
  const [focusCard, setFocusCard] = useState(0)
  /** Channel chosen on the home screen: TV opens playing it, and closing the player goes back home. */
  const [watchFromHome, setWatchFromHome] = useState<string>()
  useEffect(() => {
    if (focusCard) focusFirstCard()
  }, [focusCard])

  const pick = (s: Section) => {
    setSection(s)
    changePrefs({ section: s })
    setConsole('all')
    setFilter('all')
    setSelected(undefined)
    say('')
    setQuery('')
    window.scrollTo(0, 0)
  }

  const toggleFullscreen = async () => {
    try {
      await setFullscreen(!tv)
      setTv(!tv)
      // Stays on the same screen and game; only picks an item if nothing is selected.
      const el = document.activeElement as HTMLElement | null
      if (el?.closest('main')) setTimeout(() => reveal(el), RESIZED)
      else if (!tv) setFocusCard((n) => n + 1)
    } catch (e) {
      fail(e)
    }
  }

  const counts = useMemo(() => {
    const counts = new Map<Section, number>([['all', items.length]])
    // A game in two stores appears in both sections.
    items.forEach((i) => new Set([i, ...(i.copies ?? [])].map((c) => c.source)).forEach((s) => counts.set(s, (counts.get(s) ?? 0) + 1)))
    return counts
  }, [items])

  // If the section became empty (e.g. the last shortcut was deleted), goes back to All.
  const available: Section[] = ['home', ...counts.keys(), 'tv', 'stats']
  const order = orderSections(available, prefs.order, prefs.hiddenSections)
  const known = order.includes(wanted) ? wanted : loaded ? order[0] : wanted
  // Searching from Home looks everywhere.
  const section = (known === 'home' || known === 'stats') && query ? 'all' : known
  // Each section remembers its own view and order.
  const { view, sort, group } = { view: prefs.view, sort: prefs.sort, group: 'none' as Group, ...prefs.sections[section] }
  const setSectionPrefs = (change: { view?: typeof view; sort?: Sort; group?: Group }) =>
    changePrefs({ sections: { ...prefs.sections, [section]: { ...prefs.sections[section], ...change } } })

  const consoles = [...new Set(items.flatMap((i) => (i.source === 'emulator' && i.console ? [i.console] : [])))].sort()
  const activeConsole = consoles.includes(console_) ? console_ : 'all'
  const collection = collections.find((c) => c.id === filter)
  const now = Date.now() / 1000

  const passes = (i: Item) => {
    if (filter === 'favorites') return i.favorite
    if (filter === 'recent') return i.running || i.status === 'playing' || (!i.status && (i.last ?? 0) > now - RECENT)
    if (filter === 'never') return !i.last
    if (filter === 'missing') return i.missing
    if (filter === 'app' || filter === 'site') return i.kind === filter
    if (filter === 'backlog' || filter === 'beaten' || filter === 'dropped') return i.status === filter
    return !collection || collection.items.includes(i.id)
  }
  const inSection = (filter === 'missing' ? everything : everything.filter((i) => !i.owned)).filter(
        (i) =>
          (section === 'all' || i.source === section || i.copies?.some((c) => c.source === section)) &&
          (section !== 'emulator' || activeConsole === 'all' || i.console === activeConsole) &&
          passes(i),
  )
  const auto = isAuto(filter) ? filter : undefined
  const visible = search(query, auto ? AUTO[auto](inSection) : inSection.sort(ORDER[sort]))

  const label = (s: Section) => (s === 'home' ? t('Home') : s === 'all' ? t('All') : s === 'stats' ? t('Stats') : s === 'tv' ? t('TV') : SOURCE_LABEL[s])
  const filters: [Filter, string][] = [
    ...FILTERS,
    // Only appear when they have something to show.
    ...(Object.keys(AUTO) as Auto[]).filter((a) => AUTO[a](items).length > 0).map((a): [Filter, string] => [a, AUTO_LABEL[a]]),
    ...(items.some((i) => i.kind === 'app') ? [['app', t('Apps')] as [Filter, string]] : []),
    ...(items.some((i) => i.kind === 'site') ? [['site', t('Websites')] as [Filter, string]] : []),
    ...(everything.some((i) => i.missing) ? [['missing', t('Not installed#section')] as [Filter, string]] : []),
    // Only the statuses in use, to keep the bar uncluttered.
    ...(['backlog', 'beaten', 'dropped'] as const).filter((s) => items.some((i) => i.status === s)).map((s): [Filter, string] => [s, STATUS_LABEL[s]]),
    ...collections.map((c): [Filter, string] => [c.id, c.name]),
  ]
  const openView = (v: SavedView) => {
    pick(v.section)
    setFilter(v.filter as Filter)
    setQuery(v.query)
    setConsole(v.console)
    changePrefs({ section: v.section, sections: { ...prefs.sections, [v.section]: { view: v.view, sort: v.sort, group: v.group } } })
  }
  const saveView = (name: string) => {
    const now: SavedView = { name, section, filter, query, console: activeConsole, view, sort, group }
    changePrefs({ views: [...prefs.views.filter((v) => v.name !== name), now] })
    say(t('View {0} saved.', name))
  }
  const views = prefs.views.filter((v) => section === 'all' || v.section === section)
  const openedView = prefs.views.find((v) => v.section === section && v.filter === filter && v.query === query && v.console === activeConsole && v.view === view && v.sort === sort && v.group === group)

  /** Any game from what is on screen, without repeating the last one. */
  const surprise = () => {
    const pool = (isPage(section) ? items : visible).filter((i) => !i.missing && i.kind !== 'app' && i.kind !== 'site')
    const others = pool.filter((i) => i.id !== lastSurprise.current)
    const from = others.length > 0 ? others : pool
    const game = from[Math.floor(Math.random() * from.length)]
    if (!game) return say(t('No games to pick from here.'))
    lastSurprise.current = game.id
    setPage(game.id)
  }
  const toggleView = () => setSectionPrefs({ view: view === 'grid' ? 'focus' : 'grid' })

  const startSelecting = () => {
    if (isPage(section)) pick('all')
    setSectionPrefs({ view: 'grid' })
    setSelected(new Set())
  }
  const toggleSelected = (item: Item) =>
    setSelected((old) => {
      const now = new Set(old)
      if (!now.delete(item.id)) now.add(item.id)
      return now
    })

  const commands = (): Command[] => [
    ...[...items].sort(ORDER.last).map((i) => ({
      name: i.name,
      detail: i.console ?? SOURCE_LABEL[i.source],
      item: i.id,
      run: () => (i.missing ? setPage(i.id) : play(i)),
      more: () => setPage(i.id),
    })),
    ...order.map((s) => ({ name: t('Go to {0}', label(s)), detail: t('Section'), run: () => pick(s) })),
    ...filters.slice(1).map(([f, name]) => ({
      name: t('Show {0}', name),
      detail: typeof f === 'number' ? t('Collection') : t('Filter'),
      run: () => {
        pick('all')
        setFilter(f)
      },
    })),
    { name: t('Open settings'), detail: t('Command'), run: () => setSettings(true) },
    ...prefs.views.map((v) => ({ name: t('Open view {0}', v.name), detail: t('View'), run: () => openView(v) })),
    { name: t('Random game'), detail: t('Command'), run: surprise },
    { name: t('Refresh library'), detail: t('Command'), run: updateLibrary },
    { name: t('Select several games'), detail: t('Command'), run: startSelecting },
    { name: t('Get missing game info'), detail: t('Command'), run: fetchAll },
    { name: t('Power'), detail: t('Command'), run: () => setPower(true) },
    { name: t('Wishlist'), detail: t('Command'), run: () => setWishing(true) },
    ...extensions.map((e) => ({ name: e.name, detail: t('Extension'), run: () => runExtension(e.id).then(() => say(t('{0} started.', e.name)), fail) })),
    { name: t('Quick guide'), detail: t('Command'), run: () => setGuide(true) },
    { name: t('Setup assistant'), detail: t('Command'), run: () => setSetup(true) },
    { name: t('Set up a console'), detail: t('Command'), run: () => setWizard(true) },
    { name: t('Find games on this PC'), detail: t('Command'), run: () => setSearching(true) },
    { name: t('Add shortcut'), detail: t('Command'), run: () => setShortcut(null) },
    ...(prefs.hiddenApps.length > 0 ? [{ name: t('Show all streaming apps on the home screen'), detail: t('Command'), run: () => changePrefs({ hiddenApps: [] }) }] : []),
    { name: view === 'grid' ? t('Use Focus view') : t('Use grid view'), detail: t('Command'), run: toggleView },
    { name: tv ? t('Exit full screen') : t('Full screen'), detail: t('Command'), run: toggleFullscreen },
    ...prefs.profiles.map((p) => ({ name: t('Use the {0} look', p.name), detail: t('Appearance'), run: () => changePrefs({ look: p.look }) })),
  ]

  const focused = () => {
    const el = document.activeElement as HTMLElement | null
    const id = el?.dataset.card ?? el?.closest<HTMLElement>('.featured')?.dataset.item
    const item = topDialog() ? undefined : everything.find((i) => i.id === id)
    return { el, item }
  }

  const goHome = () => {
    pick('home')
    setFocusCard((n) => n + 1)
  }

  const keys = {
    back: () => {
      const dialog = topDialog()
      const button = document.querySelector<HTMLElement>('main [data-back]')
      const field = document.querySelector('.search')
      if (dialog) dialog.close()
      else if (query || document.activeElement === field) {
        // Leaves the search for the games.
        setQuery('')
        if (field instanceof HTMLElement) field.blur()
        setFocusCard((n) => n + 1)
      } else if (selected) setSelected(undefined)
      else if (button) button.click()
      else if (section !== 'home') goHome()
      else if (tv) toggleFullscreen()
      else (document.activeElement as HTMLElement | null)?.blur()
    },
    section: (step: 1 | -1) => {
      if (topDialog()) return
      pick(order[(order.indexOf(section) + step + order.length) % order.length])
      setFocusCard((n) => n + 1)
    },
    toggleFullscreen: () => {
      if (!topDialog()) toggleFullscreen()
    },
    hide: () => {
      const { el, item } = focused()
      const app = el?.dataset.app
      if (app && !topDialog()) {
        const next = el?.nextElementSibling ?? el?.previousElementSibling
        if (next instanceof HTMLElement) next.focus()
        changePrefs({ hiddenApps: [...prefs.hiddenApps, app] })
        setNotice({ text: t('{0} left the home screen.', el?.querySelector('strong')?.textContent ?? ''), error: false, undo: () => changePrefs({ hiddenApps: prefs.hiddenApps }) })
        return
      }
      if (!item) return
      // Focus moves to the neighbor before the card disappears.
      const next = el?.nextElementSibling ?? el?.previousElementSibling
      if (next instanceof HTMLElement) next.focus()
      actions.hide(item)
    },
    menu: () => {
      if (topDialog()?.matches('.item-menu')) return
      const at = itemAt(document.activeElement)
      if (at) setMenu(at)
    },
    details: () => {
      const { item } = focused()
      if (item) setPage(item.id)
    },
    favorite: () => {
      const { item } = focused()
      if (item) actions.favorite(item, !item.favorite)
    },
    random: () => {
      if (!topDialog()) surprise()
    },
    palette: () => {
      const dialog = topDialog()
      if (dialog?.matches('.palette')) dialog.close()
      else if (!dialog) setPalette(true)
    },
    search: () => {
      const field = document.querySelector<HTMLInputElement>('.search')
      if (topDialog() || !field) return
      field.focus()
      setTyping(field)
    },
    type: (field: HTMLInputElement) => {
      if (!field.readOnly) setTyping(field)
    },
  }

  // Keyboard and controller are connected once and always call the current actions.
  // The new section appears gradually.
  useEffect(() => {
    if (!document.documentElement.matches('.motion-off')) document.querySelector('main')?.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 180, easing: 'ease-out' })
  }, [section, view])
  const latest = useRef(keys)
  useEffect(() => {
    latest.current = keys
  })
  useEffect(
    () =>
      startNavigation({
        back: () => latest.current.back(),
        section: (step) => latest.current.section(step),
        toggleFullscreen: () => latest.current.toggleFullscreen(),
        hide: () => latest.current.hide(),
        menu: () => latest.current.menu(),
        details: () => latest.current.details(),
        favorite: () => latest.current.favorite(),
        random: () => latest.current.random(),
        palette: () => latest.current.palette(),
        search: () => latest.current.search(),
        type: (field) => latest.current.type(field),
      }),
    [],
  )

  useEffect(() => listenContextMenu(setMenu), [])

  const library_: LibraryProps = { actions, items, pins: prefs.pins, hiddenFields: prefs.hiddenFields, collections, onCollections: () => reload().catch(fail), onError: fail }
  const opened = everything.find((i) => i.id === page)
  const menuItem = everything.find((i) => i.id === menu?.id)
  const covered = everything.find((i) => i.id === covering)
  const marked = everything.find((i) => i.id === marking)
  const edited = everything.find((i) => i.id === editing)
  const split = !isPage(section) && view === 'focus' && visible.length > 0

  type Tool = [IconName, string, () => void]
  /** Find and play, grow the library, and the launcher itself. */
  const tools: Tool[][] = [
    [
      ['command', t('Go anywhere (Ctrl+K)'), () => setPalette(true)],
      ['random', t('Random game'), surprise],
      ['wish', t('Wishlist'), () => setWishing(true)],
    ],
    [
      ['find', t('Find games'), () => setSearching(true)],
      ['add', t('Add shortcut'), () => setShortcut(null)],
    ],
    [
      ['info', t('Quick guide'), () => setGuide(true)],
      ['settings', t('Settings'), () => setSettings(true)],
      ...(tv ? [['power', t('Power'), () => setPower(true)] as Tool] : []),
      tv ? ['exit', t('Exit full screen'), toggleFullscreen] : ['full', t('Full screen'), toggleFullscreen],
    ],
  ]
  const pinned = prefs.pins.flatMap((id) => items.find((i) => i.id === id) ?? [])
  const recent = items.filter((i) => i.last && !i.missing && !pinned.includes(i)).sort(ORDER.last).slice(0, QUICK)

  return (
    <div className={split || section === 'home' || section === 'tv' ? 'app framed split' : 'app framed'}>
      <Backdrop look={prefs.look} items={items} />
      <Titlebar pinned={pinned} recent={recent} onOpen={actions.open}>
        <SectionBar
          sections={order.filter((s) => HOME_BAR.includes(s)).map((s) => ({ id: s, label: s === 'all' ? t('Games') : label(s) }))}
          current={STORES_OF(order).includes(section) ? 'all' : section}
          onPick={pick}
          onMove={(from, to) => changePrefs({ order: moveTo(orderSections(available, prefs.order, []), from, to) })}
        />
        <input className="search" aria-label={t('Search')} placeholder={t('Search')} value={query} onChange={(e) => setQuery(e.target.value)} />
        {(section === 'home' ? [tools.flat().filter(([icon]) => HOME_TOOLS.includes(icon))] : tools).map((group, n) => (
          <div key={n} className="tools" role="group">
            {group.map(([icon, name, run]) => <Button key={name} variant="subtle" icon={icon} tip={name} onClick={run} />)}
          </div>
        ))}
      </Titlebar>

      {(section === 'all' || STORES_OF(order).includes(section)) && STORES_OF(order).length > 0 && (
        <nav className="chips bar" data-nav aria-label={t('Stores')}>
          {(['all', ...STORES_OF(order)] as Section[]).map((s) => (
            <button key={s} data-choose className={section === s ? 'on' : ''} aria-pressed={section === s} onClick={() => pick(s)}>
              {label(s)}{counts.get(s) !== undefined && <small> {counts.get(s)}</small>}
            </button>
          ))}
        </nav>
      )}

      {section === 'emulator' && (
        <nav className="chips bar" data-nav aria-label={t('Consoles')}>
          {['all', ...consoles].map((c) => (
            <button key={c} className={activeConsole === c ? 'on' : ''} onClick={() => setConsole(c)}>
              {icons[c] && <img className="console-icon" src={icons[c]} alt="" />}
              {c === 'all' ? t('All consoles') : c}
            </button>
          ))}
          <span className="gap" />
          <Button size="s" variant="subtle" icon="add" onClick={() => setWizard(true)}>{t('Set up a console')}</Button>
        </nav>
      )}

      {!isPage(section) && (
        <nav className="chips bar" data-nav aria-label={t('Filters')}>
          {filters.map(([f, name]) => {
            const on = filter === f || (f === 'all' && typeof filter === 'number' && !collection)
            return <button key={f} aria-pressed={on} className={on ? 'on' : ''} onClick={() => setFilter(f)}>{name}</button>
          })}
          {views.map((v) => <button key={`v${v.name}`} title={t('Saved view')} aria-pressed={openedView === v} className={openedView === v ? 'saved on' : 'saved'} onClick={() => openView(v)}>{v.name}</button>)}
          <span className="gap" />
          <Button
            size="s"
            variant="subtle"
            icon="sort"
            hidden={auto !== undefined}
            title={t('Change the order')}
            onClick={() => setSectionPrefs({ sort: next(Object.keys(SORTS) as Sort[], sort) })}
          >
            {t('Sort: ')}{SORTS[sort]}
          </Button>
          {view === 'grid' && (
            <Button size="s" variant="subtle" icon="group" title={t('Change the grouping')} onClick={() => setSectionPrefs({ group: next(Object.keys(GROUPS) as Group[], group) })}>
              {t('Group: ')}{GROUPS[group]}
            </Button>
          )}
          {!openedView && <Button size="s" variant="subtle" icon="bookmark" onClick={() => setSavingView(true)}>{t('Save view')}</Button>}
          <Button size="s" variant="subtle" icon="select" aria-pressed={selected !== undefined} onClick={() => (selected ? setSelected(undefined) : startSelecting())}>{t('Select')}</Button>
          <Button size="s" variant="subtle" icon={view === 'grid' ? 'grid' : 'list'} title={t('Switch between the grid and the detailed list')} onClick={toggleView}>
            {t('View: ')}{view === 'grid' ? t('Grid') : t('Focus')}
          </Button>
        </nav>
      )}

      {errors.length > 0 && <p className="notice error" role="alert">{errors.join(' · ')}</p>}
      {notice.text && <p className={notice.error ? 'notice error' : 'notice'} role="status">{notice.text} {notice.undo && <button className="link" onClick={notice.undo}>{t('Undo')}</button>}</p>}

      {section === 'home' && loaded && (
        <Home
          items={items}
          collections={collections}
          actions={actions}
          hiddenApps={prefs.hiddenApps}
          onWatch={(key) => {
            setWatchFromHome(key)
            pick('tv')
          }}
          onSection={pick}
          onAddApp={() => setShortcut(null)}
          onError={fail}
        />
      )}
      {split && <FocusView list={visible} {...library_} />}
      {section === 'stats' && (
        <Stats items={library.filter((i) => !i.owned)} goal={prefs.goal} onGoal={(goal) => changePrefs({ goal })} onOpen={actions.open} onBack={goHome} onError={fail} />
      )}
      {section === 'tv' && (
        <TvPage
          prefs={prefs.tv}
          query={query}
          start={watchFromHome}
          onPrefs={changeTv}
          onError={fail}
          onStarted={() => setWatchFromHome(undefined)}
          onDone={goHome}
        />
      )}
      {!isPage(section) && !split && (
        <main className={selected ? 'selecting' : undefined}>
          {(group === 'genre' || group === 'year') && items.some((i) => !i.genres && i.source !== 'manual') && (
            <p className="notice">{t('Genre and year come from each game’s info. ')}<button className="link" onClick={fetchAll}>{t('Get the missing ones')}</button></p>
          )}
          {groupItems(visible, group, { source: (i) => i.console ?? SOURCE_LABEL[i.source], status: STATUS_LABEL }).map(([name, list]) => (
            <section key={name} aria-label={name || undefined}>
              {name && <h2 className="group">{name} <small>{list.length}</small></h2>}
              <div className="grid" data-nav>
                {list.map((i) => (
                  <Card key={i.id} item={i} actions={actions} selected={selected?.has(i.id)} onSelect={selected && toggleSelected} />
                ))}
              </div>
            </section>
          ))}
          {visible.length === 0 && <p className="empty">{t('Nothing found.')}</p>}
        </main>
      )}

      {selected && !split && (
        <BulkBar
          count={selected.size}
          total={visible.length}
          collections={collections}
          onAll={() => setSelected(new Set(selected.size === visible.length ? [] : visible.map((i) => i.id)))}
          onRun={bulk}
          onClose={() => setSelected(undefined)}
        />
      )}
      <LaunchStatus nameOf={(id) => library.flatMap((i) => [i, ...(i.copies ?? [])]).find((i) => i.id === id)?.name ?? ''} />

      {tv && (
        <footer className="hints">
          <HintLine button="a">{t(' Play')}</HintLine>
          <HintLine button="y">{t(' Details')}</HintLine>
          <HintLine button="x">{t(' Options')}</HintLine>
          <HintLine button="b">{t(' Back')}</HintLine>
          <HintLine button="view">{t(' Search')}</HintLine>
          <HintLine button="stick">{t(' Random')}</HintLine>
          <HintLine button="sections">{t(' Sections')}</HintLine>
          <HintLine button="start">{t(' Exit')}</HintLine>
        </footer>
      )}

      {/* Windows opened by another come after it: the last one is in front. */}
      {opened && <GamePage key={opened.id} item={opened} onClose={() => setPage(undefined)} {...library_} />}
      {marked && (
        <MarkForm
          item={marked}
          known={[...new Set(library.flatMap((i) => (i.fields ?? []).map(([name]) => name)))].sort()}
          onClose={() => setMarking(undefined)}
          onChange={() => reload().catch(fail)}
        />
      )}
      {savingView && <SaveView names={prefs.views.map((v) => v.name)} onSave={saveView} onClose={() => setSavingView(false)} />}
      <Saver minutes={prefs.saver} trailers={prefs.look.trailers} items={items} />
      {covered && <CoverPicker item={covered} onClose={() => setCovering(undefined)} onChange={() => refresh(false).catch(fail)} />}
      {edited && <EditItem item={edited} onClose={() => setEditing(undefined)} onChange={() => refresh(false).catch(fail)} />}
      {shortcut !== undefined && (
        <ShortcutForm
          key={dropped[0]}
          itemId={shortcut}
          file={dropped[0]}
          onClose={() => {
            setDropped(dropped.slice(1))
            if (dropped.length < 2) setShortcut(undefined)
          }}
          onChange={() => refresh(false).catch(fail)}
        />
      )}
      {setup && (
        <Setup
          prefs={prefs}
          onPrefs={changePrefs}
          onChange={() => refresh().catch(fail)}
          onFind={() => setSearching(true)}
          onClose={() => {
            setSetup(false)
            changePrefs({ setup: true })
          }}
        />
      )}
      {power && <PowerMenu onClose={() => setPower(false)} onError={fail} />}
      {wizard && (
        <ConsoleWizard
          onClose={() => setWizard(false)}
          onDone={(name) => {
            say(t('{0} is ready.', name))
            refresh(false).catch(fail)
          }}
        />
      )}
      {searching && (
        <FoundGames
          onClose={() => setSearching(false)}
          onAdd={(n) => {
            say(n === 1 ? t('1 game added to Shortcuts.') : t('{0} games added to Shortcuts.', n))
            refresh().catch(fail)
          }}
        />
      )}
      {settings && (
        <Settings
          prefs={prefs}
          onPrefs={changePrefs}
          library={{
            sections: orderSections(available, prefs.order, []).map((s) => ({ id: s, label: label(s), hidden: prefs.hiddenSections.includes(s) })),
            onOrder: (next) => changePrefs({ order: next }),
            onToggle: (s) =>
              changePrefs({
                hiddenSections: prefs.hiddenSections.includes(s) ? prefs.hiddenSections.filter((x) => x !== s) : [...prefs.hiddenSections, s],
              }),
            hiddenFields: prefs.hiddenFields,
            onFields: (hiddenFields) => changePrefs({ hiddenFields }),
            hidden: library.filter((i) => i.hidden),
            collections,
            onCollections: library_.onCollections,
            showHidden: prefs.showHidden,
            onShowHidden: (showHidden) => changePrefs({ showHidden }),
            views: prefs.views.map((v) => v.name),
            onRemoveView: (name) => changePrefs({ views: prefs.views.filter((v) => v.name !== name) }),
            onShow: (item) => change(item, setHidden(item, false), { hidden: false }),
          }}
          onClose={() => setSettings(false)}
          onKeyChange={() => refresh().catch(fail)}
          onSetup={() => setSetup(true)}
          onGuide={() => setGuide(true)}
          onExtensions={loadExtensions}
        />
      )}
      {guide && <Guide onClose={() => setGuide(false)} />}
      {wishing && <Wishes onClose={() => setWishing(false)} />}
      {palette && <Palette commands={commands()} onClose={() => setPalette(false)} />}
      {menu && menuItem && (
        <ItemMenu
          at={menu}
          item={menuItem}
          actions={actions}
          pins={prefs.pins}
          collections={collections}
          onCollections={() => reload().catch(fail)}
          onDelete={(i) =>
            deleteShortcut(i.id)
              .then(() => reload())
              .then(() => {
                setPage(undefined)
                say(t('{0} was removed from the library.', i.name))
              })
              .catch(fail)
          }
          onClose={() => setMenu(undefined)}
          onError={fail}
        />
      )}
      {typing && (
        <Keyboard
          field={typing}
          onClose={() => {
            setTyping(undefined)
            // From the search, goes straight to the results.
            if (typing.matches('.search')) setFocusCard((n) => n + 1)
          }}
        />
      )}
    </div>
  )
}
