// Live TV calls to the core. Outside the app (browser preview), the lists come back empty.
import { listen } from '@tauri-apps/api/event'
import { inTauri, invoke } from './api'
import { locale } from './i18n'

export interface TvSource {
  id: number
  name: string
  kind: 'm3u' | 'xtream'
  connections: number
  refreshed: number | null
  error: string | null
  expires: number | null
  channels: number
}

export interface Channel {
  key: string
  source: number
  name: string
  group: string
  logo: string | null
  number: number | null
  epg_id: string | null
  favorite: boolean
  hidden: boolean
  group_hidden: boolean
  radio: boolean
  archive: number
}

export interface Show {
  start: number
  stop: number
  title: string
  description: string
}

export type Shows = Record<string, Show[]>

export interface SourceForm {
  id: number | null
  name: string
  kind: 'm3u' | 'xtream'
  connections: number
  url: string
  server: string
  user: string
  pass: string
  guide: string
}

export interface SourceEdit extends Omit<SourceForm, 'id' | 'pass'> {
  has_password: boolean
}

export type Buffer = 'fast' | 'balanced' | 'stable'

export interface PlayerEvent {
  key: string
  state: 'loading' | 'playing' | 'reconnecting' | 'failed' | 'ended'
  ms: number | null
  attempt: number | null
  error: string | null
}

export interface Track {
  id: string
  kind: 'audio' | 'sub'
  title: string
  selected: boolean
}

/** Outside the app, `?tv` fills the screen with sample channels, to check the layout. */
const demo = !inTauri && new URLSearchParams(window.location.search).has('tv')
const DEMO_NAMES = ['Notícias 24h', 'Esporte Total', 'Filmes Clássicos', 'Desenhos', 'Documentários', 'Música Ao Vivo', 'Culinária', 'Viagens', 'Ciência', 'Séries']
const demoChannels = (): Channel[] =>
  Array.from({ length: 40 }, (_, n) => ({
    key: `1:demo${n}`, source: 1, name: `${DEMO_NAMES[n % 10]}${n >= 10 ? ` ${Math.floor(n / 10) + 1}` : ''}`, group: ['Notícias', 'Esportes', 'Filmes', 'Infantil'][n % 4],
    logo: null, number: n + 1, epg_id: `demo${n}`, favorite: n % 7 === 0, hidden: false, group_hidden: false, radio: false, archive: 0,
  }))
const demoShows = (from: number, to: number): Shows => {
  const out: Shows = {}
  demoChannels().forEach((c, n) => {
    const list: Show[] = []
    for (let at = Math.floor(from / 1800) * 1800 - (n % 3) * 600; at < to; at += 1800 + (n % 4) * 900) list.push({ start: at, stop: at + 1800 + (n % 4) * 900, title: `${c.name}: programa das ${new Date(at * 1000).getHours()}h`, description: 'Descrição de exemplo do programa.' })
    out[c.key] = list
  })
  return out
}

export const tvSources = async (): Promise<TvSource[]> =>
  inTauri ? invoke('tv_sources') : demo ? [{ id: 1, name: 'Exemplo', kind: 'xtream', connections: 1, refreshed: Date.now() / 1000, error: null, expires: null, channels: 40 }] : []
export const getSource = (id: number) => invoke<SourceEdit>('tv_get_source', { id })
export const saveSource = (form: SourceForm) => invoke<number>('tv_save_source', { form })
export const removeSource = (id: number) => invoke<void>('tv_remove_source', { id })
export const readMessage = (text: string) => invoke<{ server: string; user: string; pass: string } | null>('tv_read_message', { text })
export const refreshTv = async (id: number | null, stale: boolean): Promise<TvSource[]> => (inTauri ? invoke('tv_refresh', { id, stale }) : [])
/** `watched` is the history with when each channel was last watched, in seconds since 1970. */
export const tvChannels = async (): Promise<{ channels: Channel[]; now: Shows; history: string[]; watched: [string, number][] }> =>
  inTauri ? invoke('tv_channels')
  : demo ? { channels: demoChannels(), now: demoShows(Date.now() / 1000 - 3600, Date.now() / 1000 + 4 * 3600), history: ['1:demo3'], watched: [['1:demo3', Date.now() / 1000 - 5400]] }
  : { channels: [], now: {}, history: [], watched: [] }
export const tvNow = async (): Promise<Shows> => (inTauri ? invoke('tv_now') : {})
export const tvGuide = async (keys: string[], from: number, to: number): Promise<Shows> => (inTauri ? invoke('tv_guide', { keys, from, to }) : demo ? demoShows(from, to) : {})
export const tvSearch = async (words: string): Promise<[string, Show][]> => (inTauri ? invoke('tv_search', { words }) : [])
export const setChannelFavorite = (key: string, on: boolean) => invoke<void>('tv_set_favorite', { key, on })
export const setChannelHidden = (key: string, on: boolean) => invoke<void>('tv_set_hidden', { key, on })
export const setChannelNumber = (key: string, number: number | null) => invoke<void>('tv_set_number', { key, number })
export const setGuideId = (key: string, id: string) => invoke<void>('tv_set_guide_id', { key, id })
export const guideChannels = (source: number) => invoke<string[]>('tv_guide_channels', { source })
export const setGroupHidden = (source: number, group: string, hidden: boolean) => invoke<void>('tv_set_group_hidden', { source, group, hidden })
export const playChannel = (key: string, buffer: Buffer, format: 'ts' | 'm3u8', volume: number) => invoke<void>('tv_play', { key, buffer, format, volume })
export const stopTv = () => invoke<void>('tv_stop')
export const closeTv = async () => (inTauri ? invoke<void>('tv_close') : undefined)
export const placeVideo = async (x: number, y: number, width: number, height: number, visible: boolean) =>
  inTauri ? invoke<void>('tv_place', { x, y, width, height, visible }) : undefined
export const setPlayer = (name: string, value: string) => invoke<void>('tv_set', { name, value })
export const getTracks = async (): Promise<Track[]> => (inTauri ? invoke('tv_tracks') : [])
export const getStreamInfo = async (): Promise<[string, string][]> => (inTauri ? invoke('tv_info') : [])
const none = async () => () => undefined
export const onPlayer = (run: (e: PlayerEvent) => void) => (inTauri ? listen<PlayerEvent>('tv-player', (e) => run(e.payload)) : none())
export const onTvProgress = (run: (e: { source: number; step: 'channels' | 'guide' | 'done' }) => void) =>
  inTauri ? listen<{ source: number; step: 'channels' | 'guide' | 'done' }>('tv-progress', (e) => run(e.payload)) : none()

/** Channels as they appear: hidden ones and those of hidden groups leave, unless asked for. */
export const shown = (all: Channel[], showHidden = false) => all.filter((c) => showHidden || (!c.hidden && !c.group_hidden))

/** Program on now, from the list of the channel's next programs. */
export const onNow = (shows: Show[] | undefined, at: number) => shows?.find((s) => s.start <= at && s.stop > at)
export const after = (shows: Show[] | undefined, at: number) => shows?.find((s) => s.start > at)

/** Hour and minute, in the screen's language. */
export const clock = (at: number) => new Date(at * 1000).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
