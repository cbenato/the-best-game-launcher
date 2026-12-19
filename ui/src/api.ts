import { convertFileSrc, invoke as call } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { joinCopies } from './library'
import { ITEMS, type Item, type Kind, type Source, type Status } from './data'
import { translateCore, type Language } from './i18n'

/** Outside the app, `?items=500` fills the sample library to measure performance. */
function sample(): Item[] {
  const count = Number(new URLSearchParams(window.location.search).get('items')) || ITEMS.length
  return Array.from({ length: count }, (_, n) => {
    const item = ITEMS[n % ITEMS.length]
    return n < ITEMS.length ? item : { ...item, id: `${item.id}-${n}`, name: `${item.name} ${n}` }
  })
}

/** Calls the core. Errors come back already in the screen's language. */
export const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> =>
  call<T>(command, args).catch((e) => {
    throw translateCore(String(e))
  })

interface CoreItem {
  id: string
  source: Source
  kind: Kind
  name: string
  cover: string | null
  icon: string | null
  console: string | null
}
interface Library {
  items: CoreItem[]
  hidden: string[]
  favorites: string[]
  usage: Record<string, { last: number; seconds: number }>
  collections: Collection[]
  status: Record<string, [Status, number | null]>
  links: Record<string, string>
  console_icons: Record<string, string>
  facts: Record<string, { genres: string[]; developers: string[]; year: number | null }>
  added: Record<string, number>
  marks: Record<string, Mark>
  owned: string[]
  missing: string[]
  running: string[]
  errors: string[]
}

/** Cover badge and fields created by the person. */
export interface Mark {
  badge: string
  color: string
  fields: [string, string][]
}

export interface Collection {
  id: number
  name: string
  items: string[]
}

export const inTauri = '__TAURI_INTERNALS__' in window
/** The in-game overlay is another window with the same files. In the browser, `?overlay` shows it. */
export const isOverlay = inTauri ? getCurrentWindow().label === 'overlay' : new URLSearchParams(window.location.search).has('overlay')
export const onWindows = navigator.userAgent.includes('Windows')

const hue = (s: string) => [...s].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7)

/** Real library in the app; sample data in the browser. With `scan`, scans the stores again. */
export async function loadLibrary(scan: boolean): Promise<{ items: Item[]; collections: Collection[]; icons: Record<string, string>; errors: string[] }> {
  if (!inTauri) return { items: sample(), collections: [], icons: {}, errors: [] }
  const lib = await invoke<Library>('get_library', { scan })
  const hidden = new Set(lib.hidden)
  const favorites = new Set(lib.favorites)
  const running = new Set(lib.running)
  const owned = new Set(lib.owned)
  const missing = new Set([...lib.missing, ...lib.owned])
  return {
    items: joinCopies(lib.items.map((i) => ({
      id: i.id,
      name: i.name,
      source: i.source,
      kind: i.kind,
      console: i.console ?? undefined,
      hue: hue(i.id),
      cover: i.cover ? convertFileSrc(i.cover) : undefined,
      icon: i.icon ? convertFileSrc(i.icon) : undefined,
      hidden: hidden.has(i.id),
      favorite: favorites.has(i.id),
      running: running.has(i.id),
      missing: missing.has(i.id),
      owned: owned.has(i.id) || undefined,
      added: lib.added[i.id],
      badge: lib.marks[i.id]?.badge || undefined,
      color: lib.marks[i.id]?.color || undefined,
      fields: lib.marks[i.id]?.fields,
      genres: lib.facts[i.id]?.genres,
      developers: lib.facts[i.id]?.developers,
      year: lib.facts[i.id]?.year ?? undefined,
      last: lib.usage[i.id]?.last,
      seconds: lib.usage[i.id]?.seconds,
      status: lib.status[i.id]?.[0],
      finished: lib.status[i.id]?.[1] ?? undefined,
    })), lib.links),
    collections: lib.collections,
    icons: Object.fromEntries(Object.entries(lib.console_icons).map(([name, path]) => [name, convertFileSrc(path)])),
    errors: lib.errors.map((e) => translateCore(e)),
  }
}

/** Cover addresses, in order: local cache and, only if missing or failing, the Steam server. */
export function coverUrls(item: Item): string[] {
  const urls = item.cover ? [item.cover] : []
  const appid = /^steam:(\d+)$/.exec(item.id)?.[1]
  if (appid) {
    urls.push(`https://shared.steamstatic.com/store_item_assets/steam/apps/${appid}/library_600x900.jpg`)
  }
  return urls
}

/** Cover found on the internet and stored on the PC, or `undefined` if there is none. */
export async function fetchCover(item: Item): Promise<string | undefined> {
  if (!inTauri) return undefined
  const path = await invoke<string | null>('fetch_cover', { id: item.id })
  return path ? convertFileSrc(path) : undefined
}

export async function hasSgdbKey(): Promise<boolean> {
  return inTauri && invoke<boolean>('has_sgdb_key')
}

/** Checks and stores the key; empty text deletes the current one. */
export async function setSgdbKey(key: string): Promise<void> {
  if (!inTauri) throw new Error('Only available in the app')
  await invoke('set_sgdb_key', { key })
}

export const hasSteamKey = async (): Promise<boolean> => inTauri && invoke<boolean>('has_steam_key')
export const setSteamKey = (key: string) => invoke<void>('set_steam_key', { key })
export interface Theme { id: string; name: string; author: string; look: unknown }
export const getThemes = async (): Promise<Theme[]> => (inTauri ? invoke('get_themes') : [])
export const getThemeStyle = (id: string) => invoke<{ css: string; folder: string }>('get_theme_style', { id })
/** Asks for a .zip. `null` if the person cancels. */
export const installTheme = () => invoke<string | null>('install_theme')
export const createExample = (kind: 'themes' | 'extensions') => invoke<void>('create_example', { kind })
export const openPackFolder = (kind: 'themes' | 'extensions') => invoke<void>('open_pack_folder', { kind })
export interface Extension {
  id: string
  name: string
  description: string
  event: 'app-start' | 'game-start' | 'game-exit' | 'command'
  program: string
  enabled: boolean
}
export const getExtensions = async (): Promise<Extension[]> => (inTauri ? invoke('get_extensions') : [])
export const setExtension = (id: string, on: boolean) => invoke<void>('set_extension', { id, on })
export const runExtension = (id: string) => invoke<void>('run_extension', { id })
export interface Update { current: string; portable: boolean; folder: string | null; found: string | null }
export const getUpdate = async (): Promise<Update> => (inTauri ? invoke('get_update') : { current: '0.0.0', portable: false, folder: null, found: null })
export const pickUpdateFolder = () => invoke<boolean>('pick_update_folder')
export const openUpdateFolder = () => invoke<void>('open_update_folder')
export interface Wish {
  appid: number
  name: string
  release: string
  coming_soon: boolean
  price: string
  discount: number
  image?: string
}
export const getWishes = async (): Promise<Wish[]> =>
  inTauri ? (await invoke<Wish[]>('get_wishes')).map((w) => ({ ...w, image: w.image && convertFileSrc(w.image) })) : []
export const searchWishes = (term: string) => invoke<{ appid: number; name: string }[]>('search_wishes', { term })
export const addWish = (appid: number) => invoke<void>('add_wish', { appid })
export const removeWish = (appid: number) => invoke<void>('remove_wish', { appid })
export const openWish = (appid: number) => invoke<void>('open_wish', { appid })
export const refreshWishes = async (force: boolean): Promise<{ name: string; news: 'released' | 'discount'; discount: number }[]> =>
  inTauri ? invoke('refresh_wishes', { force }) : []
export const importWishes = () => invoke<{ added: number; left: number }>('import_wishes')
export const getManual = async (id: string): Promise<string | null> => (inTauri ? invoke('get_manual', { id }) : null)
export const setManual = (id: string, path: string | null) => invoke<void>('set_manual', { id, path })
export const openManual = (id: string) => invoke<void>('open_manual', { id })
/** Builds the cover from the game's art and logo. */
export const composeCover = (id: string) => invoke<void>('compose_cover', { id })
export const hasIgdbKeys = async (): Promise<boolean> => inTauri && invoke<boolean>('has_igdb_keys')
export const setIgdbKeys = (key: string, id: string) => invoke<void>('set_igdb_keys', { id, key })
/** Opens the install in the original store. */
export const install = (id: string) => invoke<void>('install', { id })

export interface CoverOption {
  url: string
  thumb: string
  author: string
}
export const coverOptions = (id: string, term?: string) => invoke<CoverOption[]>('cover_options', { id, term: term ?? null })
export const chooseCover = (id: string, url: string) => invoke<void>('choose_cover', { id, url })
export const setMark = (id: string, mark: Mark) => invoke<void>('set_mark', { id, mark })

/** A screen saver frame, with file paths. */
export interface Slide {
  id: string
  name: string
  hero: string
  logo: string | null
  trailer: string | null
}
export async function getShowcase(items: Item[]): Promise<Slide[]> {
  if (!inTauri) return []
  const slides = await invoke<Omit<Slide, 'name'>[]>('get_showcase', { ids: items.map((i) => i.id) })
  return slides.map((s) => ({ ...s, name: items.find((i) => i.id === s.id)?.name ?? '' }))
}

/** Trailer stored on the PC; downloads it the first time. */
export async function getTrailer(id: string): Promise<string | undefined> {
  const path = inTauri ? await invoke<string | null>('get_trailer', { id }) : null
  return path ? convertFileSrc(path) : undefined
}

export async function setHidden(item: Item, hidden: boolean): Promise<void> {
  if (inTauri) await invoke('set_hidden', { id: item.id, hidden })
}

export async function setFavorite(item: Item, favorite: boolean): Promise<void> {
  if (inTauri) await invoke('set_favorite', { id: item.id, favorite })
}

/** `null` clears the status. The date only applies to beaten games. */
export async function setStatus(item: Item, status: Status | null, finished?: number): Promise<void> {
  if (inTauri) await invoke('set_status', { id: item.id, status, finished: finished ?? null })
}

export const removeMissing = (id: string) => invoke<void>('remove_missing', { id })
/** Joins the copy to the main one; `null` separates. */
export const linkItems = (copy: string, main: string | null) => invoke<void>('link_items', { copy, main })

/** Known store, enabled or not, with the games found or the reason for the failure. */
export interface Store {
  source: Source
  enabled: boolean
  games: { Ok: number } | { Err: string }
}
export const getStores = async (): Promise<Store[]> => (inTauri ? invoke('get_stores') : [])
export const setStore = (source: Source, enabled: boolean) => invoke<void>('set_store', { source, enabled })
export const openLogFolder = () => invoke<void>('open_log_folder')
export const getGameFolders = async (): Promise<string[]> => (inTauri ? invoke('get_game_folders') : [])
export const setGameFolder = (path: string, on: boolean) => invoke<void>('set_game_folder', { path, on })

/** Files dropped on the window. Returns the function that disconnects. */
export function onDropFiles(run: (paths: string[]) => void): () => void {
  if (!inTauri) return () => {}
  const off = getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === 'drop') run(e.payload.paths)
  })
  return () => void off.then((f) => f())
}

/** Behavior on Windows. */
export interface System {
  tray: boolean
  on_launch: 'keep' | 'minimize' | 'tray'
  /** Open in a window, and not in full screen. */
  windowed: boolean
  hotkey: string | null
  /** The controller's Home button brings up the launcher. Only on Windows. */
  home_button: boolean
  /** Windows+1 does the same. */
  home_key: boolean
  /** Over a game, they open the overlay first. */
  overlay: boolean
  auto_saves: boolean
  language: Language | null
  autostart: boolean
}
export const getSystem = async (): Promise<System> =>
  inTauri ? invoke('get_system') : { tray: false, on_launch: 'keep', windowed: false, hotkey: null, home_button: true, home_key: true, overlay: true, auto_saves: false, language: null, autostart: false }
export const setSystem = (view: System) => invoke<void>('set_system', { view })
/** Path of the saved backup, or `null` if the person canceled. */
export const exportBackup = () => invoke<string | null>('export_backup')
/** Folder with the previous library, or `null` if the person canceled. */
export const importBackup = () => invoke<string | null>('import_backup')
export type PowerAction = 'sleep' | 'restart' | 'shutdown'
export const power = (action: PowerAction) => invoke<void>('power', { action })

export interface Drive {
  name: string
  total: number
  free: number
}
export interface Space {
  id: string
  bytes: number
  drive: string
}
export const getDrives = async (): Promise<Drive[]> => (inTauri ? invoke('get_drives') : [])
export const getStorage = async (): Promise<Space[]> => (inTauri ? invoke('get_storage') : [])

export interface Extra {
  note: string
  /** Minutes to beat. */
  estimate: number | null
  before: string | null
  after: string | null
}
export interface Achievement {
  name: string
  description: string
  icon: string
  unlocked: number
  rarity: number
}
export interface Extras extends Extra {
  diary: { id: number; at: number; text: string }[]
  achievements: { total: number; done: number; unlocked: Achievement[]; next: Achievement[] } | null
  saves: boolean
}
export const getExtras = async (id: string): Promise<Extras> =>
  inTauri ? invoke('get_extras', { id }) : { note: '', estimate: null, before: null, after: null, diary: [], achievements: null, saves: false }
export const setExtra = (id: string, extra: Extra) => invoke<void>('set_extra', { id, extra })
export const addDiary = (id: string, text: string) => invoke<void>('add_diary', { id, text })
export const deleteDiary = (entry: number) => invoke<void>('delete_diary', { entry })
export const openTimeToBeat = (id: string) => invoke<void>('open_time_to_beat', { id })
/** A game on IGDB. Times in seconds; 0 when nobody reported one. */
export interface BeatGame {
  id: number
  name: string
  year: number | null
  main: number
  extra: number
  full: number
  /** How many players reported times. */
  reports: number
  platforms: string
}
export interface TimeToBeat {
  /** null when IGDB has no matching game. */
  game: BeatGame | null
  /** The person chose the game by hand. */
  chosen: boolean
  checked: number
}
/** null when it was never fetched and there is no internet. */
export const getTimeToBeat = async (id: string, refresh = false): Promise<TimeToBeat | null> =>
  inTauri ? invoke('get_time_to_beat', { id, refresh }) : null
export const searchTimeToBeat = (words: string) => invoke<BeatGame[]>('search_time_to_beat', { words })
/** game null: not on IGDB. forget: guess from the name again. */
export const setTimeToBeat = (id: string, game: BeatGame | null, forget = false) => invoke<void>('set_time_to_beat', { id, game, forget })
/** They return how many bytes were copied. */
export const backupSaves = (id: string) => invoke<number>('backup_saves', { id })
export const restoreSaves = (id: string) => invoke<number>('restore_saves', { id })

export type LaunchStep = 'before' | 'opening' | 'waiting' | 'running' | 'done'
export const cancelLaunch = (id: string) => invoke<void>('cancel_launch', { id })
/** Closes the game by force, in whichever of its copies is open. */
export const closeGame = (item: Item) => invoke<void>('close_game', { ids: [item, ...(item.copies ?? [])].map((i) => i.id) })
/** Goes back to the game, in whichever of these copies is open. */
export const resumeGame = (ids: string[]) => invoke<void>('resume_game', { ids })
/** The overlay asks for a game's page. */
export function onOpenPage(run: (id: string) => void): () => void {
  if (!inTauri) return () => {}
  const off = listen<string>('open-page', (e) => run(e.payload))
  return () => void off.then((f) => f())
}
export function onLaunchStep(run: (id: string, step: LaunchStep) => void): () => void {
  if (!inTauri) return () => {}
  const off = listen<[string, LaunchStep]>('launch', (e) => run(...e.payload))
  return () => void off.then((f) => f())
}

export interface Session {
  id: number
  item_id: string
  /** Seconds since 1970. */
  started: number
  seconds: number
}

export const getSessions = async (): Promise<Session[]> => (inTauri ? invoke('get_sessions') : [])
export const saveSession = (session: Session) => invoke<void>('save_session', { session })
export const deleteSession = (id: number) => invoke<void>('delete_session', { id })

/** Reports when a game opens or closes. Returns the function that disconnects. */
export function onPlayed(run: () => void): () => void {
  if (!inTauri) return () => {}
  const off = listen('played', run)
  return () => void off.then((f) => f())
}

export interface Details {
  description: string
  genres: string[]
  developers: string[]
  publishers: string[]
  release: string
  score: number | null
  hero: string | null
  logo: string | null
  shots: string[]
  backdrop: string | null
  folder: string | null
  size: number | null
  sessions: Session[]
  trailer: boolean
  stale: boolean
  missing_media: boolean
}

const noDetails: Details = {
  description: '', genres: [], developers: [], publishers: [], release: '', score: null, hero: null, logo: null,
  shots: [], backdrop: null, folder: null, size: null, sessions: [], trailer: false, stale: false, missing_media: false,
}

async function details(command: string, id: string): Promise<Details> {
  if (!inTauri) return noDetails
  const d = await invoke<Details>(command, { id })
  const url = (path: string | null) => path && convertFileSrc(path)
  return { ...d, hero: url(d.hero), logo: url(d.logo), backdrop: url(d.backdrop), shots: d.shots.map((s) => convertFileSrc(s)) }
}

/** What is already on the PC, right away. */
export const getDetails = (id: string) => details('get_details', id)
/** Fetches the text and info from the internet. */
export const fetchDetails = (id: string) => details('fetch_details', id)
/** Downloads the missing images. */
export const fetchMedia = (id: string) => details('fetch_media', id)
export const openStore = (id: string) => invoke<void>('open_store', { id })
export const openFolder = (id: string) => invoke<void>('open_folder', { id })

/** Custom name and cover of a detected item; `null` uses the original. */
export interface Edit {
  name: string | null
  cover: string | null
}
export const getEdit = (id: string) => invoke<Edit>('get_edit', { id })
export const editItem = (id: string, edit: Edit) => invoke<void>('edit_item', { id, ...edit })

export const createCollection = (name: string) => invoke<number>('create_collection', { name })
export const deleteCollection = (id: number) => invoke<void>('delete_collection', { id })
export const setInCollection = (collection: number, id: string, on: boolean) =>
  invoke<void>('set_in_collection', { collection, id, on })

export const loadPrefs = async (): Promise<string | null> =>
  inTauri ? invoke('get_prefs') : localStorage.getItem('prefs')
export async function savePrefs(prefs: string): Promise<void> {
  if (inTauri) await invoke('set_prefs', { prefs })
  else localStorage.setItem('prefs', prefs)
}
export const fileUrl = (path: string) => (inTauri ? convertFileSrc(path) : path)
/** Copies and blurs the background image; returns the copy's path. */
export const importBackground = (path: string) => invoke<string>('import_background', { path })
export const getBackdrops = async (ids: string[]): Promise<string[]> =>
  inTauri ? (await invoke<string[]>('get_backdrops', { ids })).map((p) => convertFileSrc(p)) : []

/** Manual shortcut, with the same fields as the core. */
export interface Shortcut {
  id: number
  name: string
  kind: Kind
  target: string
  args: string
  cwd: string
  admin: boolean
  cover: string | null
}

export const emptyShortcut: Shortcut = {
  id: 0,
  name: '',
  kind: 'game',
  target: '',
  args: '',
  cwd: '',
  admin: false,
  cover: null,
}

export const getShortcut = (itemId: string) => invoke<Shortcut>('get_shortcut', { id: itemId })
export const saveShortcut = (shortcut: Shortcut) => invoke<void>('save_shortcut', { shortcut })
export const deleteShortcut = (itemId: string) => invoke<void>('delete_shortcut', { id: itemId })
export const pickFile = (what: 'program' | 'image' | 'script' | 'manual') => invoke<string | null>('pick_file', { what })

/** Game found on the PC that is not in the library yet. */
export interface FoundGame {
  id: string
  name: string
  detail: string
  installed: boolean
  confident: boolean
}

export const findGames = async (): Promise<FoundGame[]> => (inTauri ? invoke('find_games') : [])
/** Returns how many were added. */
export const addFound = (ids: string[]) => invoke<number>('add_found', { ids })

export interface ConsoleInfo {
  id: string
  name: string
  exts: string[]
  icon: string | null
  /** Created by the user. */
  own: boolean
  folders: string[]
  games: number
  emulator: string | null
  args: string | null
  custom: boolean
}

export interface Emulation {
  folders: string[]
  suggestions: string[]
  consoles: ConsoleInfo[]
}

export const getEmulation = async (): Promise<Emulation> =>
  inTauri ? invoke('get_emulation') : { folders: [], suggestions: [], consoles: [] }
/** Scans the emulator folders; `false` if there are none. */
export const scanEmulators = async (): Promise<boolean> => inTauri && invoke<boolean>('scan_emulators')
export const addEmulatorFolder = (path: string) => invoke<void>('add_emulator_folder', { path })
export const removeEmulatorFolder = (path: string) => invoke<void>('remove_emulator_folder', { path })
export const pickFolder = () => invoke<string | null>('pick_folder')
/** `null` goes back to automatic. */
export const setConsole = (console: string, emulator: string | null, args: string | null) =>
  invoke<void>('set_console', { console, emulator, args })

export const setConsoleFolder = (console: string, path: string, on: boolean) =>
  invoke<void>('set_console_folder', { console, path, on })
/** Creates (without id) or changes a custom console and returns the id. */
export const saveConsole = (c: { id: string | null; name: string; exts: string; icon: string | null }) =>
  invoke<string>('save_console', c)
export const deleteConsole = (id: string) => invoke<void>('delete_console', { id })

/** The window is already in full screen, as when opening. */
export const isFullscreen = async () => inTauri && (await getCurrentWindow().isFullscreen())
/** The first screen is drawn: the window may appear. */
export const windowReady = async () => {
  if (inTauri) await invoke('window_ready')
}
export async function setFullscreen(on: boolean): Promise<void> {
  if (inTauri) await getCurrentWindow().setFullscreen(on)
  else if (on) await document.documentElement.requestFullscreen()
  else if (document.fullscreenElement) await document.exitFullscreen()
}

export async function launchItem(item: Item): Promise<void> {
  if (inTauri) await invoke('launch', { id: item.id })
}

/** Streaming service on the home screen: its Windows app when installed, otherwise its site. */
export interface StreamingApp {
  id: string
  name: string
  target: string
  site: string
  /** The Windows app is installed. */
  app: boolean
  icon?: string
  /** The icon's own background color, when it has one. */
  color?: string
  /** Wide picture for the tile: the one the site shows when shared. */
  art?: string
}

/** Outside the app, `?tv` also shows the services, without icons. */
const DEMO_APPS: [string, string][] = [['netflix', 'Netflix'], ['prime', 'Prime Video'], ['hbomax', 'HBO Max'], ['disney', 'Disney+'], ['youtube', 'YouTube'], ['twitch', 'Twitch']]

export async function streamingApps(): Promise<StreamingApp[]> {
  if (!inTauri) return new URLSearchParams(window.location.search).has('tv') ? DEMO_APPS.map(([id, name]) => ({ id, name, target: '', site: '', app: false })) : []
  const list = await invoke<(Omit<StreamingApp, 'icon' | 'color' | 'art'> & { icon?: string; color?: string | null; art: string | null })[]>('streaming_apps')
  return list.map((a) => ({ ...a, icon: a.icon ? convertFileSrc(a.icon) : undefined, color: a.color ?? undefined, art: a.art ? convertFileSrc(a.art) : undefined }))
}
/** Reads a site's own icon once; then it comes from the cache. */
export const siteIcon = async (site: string): Promise<{ icon: string; color?: string } | undefined> => {
  const found = inTauri ? await invoke<{ icon: string; color: string | null } | null>('site_icon', { site }) : null
  return found ? { icon: convertFileSrc(found.icon), color: found.color ?? undefined } : undefined
}
/** A service's wide picture, read from its site once; then it comes from the cache. */
export const siteArt = async (id: string): Promise<string | undefined> => {
  const path = inTauri ? await invoke<string | null>('site_art', { id }) : null
  return path ? convertFileSrc(path) : undefined
}
export const openStreaming = (id: string) => invoke<void>('open_streaming', { id })
