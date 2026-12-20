// What the in-game overlay asks the core. Outside the app, sample data, to see the screen in the browser.
import { listen } from '@tauri-apps/api/event'
import { inTauri, invoke } from './api'

export interface Playing {
  title: string
  artist: string
  app: string
  playing: boolean
  previous: boolean
  next: boolean
  /** Seconds. Zero when the player does not tell. */
  position: number
  length: number
  /** The player accepts going to another point. */
  seek: boolean
}

export interface OverlayInfo {
  shown: boolean
  /** The game in front, and when it opened, in seconds since 1970. */
  id: string | null
  started: number
  media: Playing | null
  /** 0 to 100, and whether it is muted. */
  volume: [number, boolean] | null
  /** Percentages. */
  load: { cpu: number | null; gpu: number | null; memory: number | null }
  /** Controller battery, and whether it is charging. */
  battery: [number, boolean] | null
}

export interface Playlist {
  id: string
  title: string
  detail: string
  image: string
}
export interface Playlists {
  connected: boolean
  items: Playlist[]
}

const SAMPLE: OverlayInfo = {
  shown: true, id: null, started: Date.now() / 1000 - 4300,
  media: { title: 'Song', artist: 'Artist', app: 'Spotify', playing: true, previous: true, next: true, position: 74, length: 215, seek: true },
  volume: [60, false], load: { cpu: 23, gpu: 71, memory: 48 }, battery: [75, false],
}
const SAMPLE_LISTS: Playlists = { connected: true, items: ['Focus', 'Rock', 'Road trip', 'Lo-fi'].map((title) => ({ id: title, title, detail: 'Playlist', image: '' })) }

export const overlayInfo = async (): Promise<OverlayInfo> => (inTauri ? invoke('overlay_info') : SAMPLE)
/** The overlay appeared or left. */
export function onOverlay(run: (shown: boolean) => void): () => void {
  if (!inTauri) return () => {}
  const off = listen<boolean>('overlay', (e) => run(e.payload))
  return () => void off.then((f) => f())
}
export const openLauncher = (page?: string) => invoke<void>('overlay_launcher', { page: page ?? null })
export const closeFromOverlay = (id: string) => invoke<void>('overlay_close_game', { id })
/** Path of the picture. */
export const takeScreenshot = (name: string) => invoke<string>('overlay_screenshot', { name })

export const mediaAction = (action: 'toggle' | 'next' | 'previous') => invoke<void>('media_action', { action })
/** Goes to a point of the song, in seconds. */
export const mediaSeek = (position: number) => invoke<void>('media_seek', { position: Math.round(position) })
export const setVolume = (level: number, muted: boolean) => invoke<void>('set_volume', { level, muted })
/** Address of the cover of what is playing. Whoever asks releases it. */
export async function mediaArt(): Promise<string | undefined> {
  if (!inTauri) return undefined
  const bytes = await invoke<ArrayBuffer>('media_art')
  return bytes.byteLength > 0 ? URL.createObjectURL(new Blob([bytes])) : undefined
}

export const musicPlaylists = async (refresh: boolean): Promise<Playlists> => (inTauri ? invoke('music_playlists', { refresh }) : SAMPLE_LISTS)
export const musicPlay = (id: string) => invoke<void>('music_play', { id })
/** With an account already in the site, its playlists. Otherwise the sign-in page opens and the list comes empty. */
export const musicConnect = () => invoke<Playlists>('music_connect')
/** The person finished signing in. */
export function onMusicConnected(run: () => void): () => void {
  if (!inTauri) return () => {}
  const off = listen('music', run)
  return () => void off.then((f) => f())
}
export const musicDisconnect = () => invoke<void>('music_disconnect')
