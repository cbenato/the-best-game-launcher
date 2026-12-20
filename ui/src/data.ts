import { t } from './i18n.ts'
export type Source = 'steam' | 'epic' | 'riot' | 'xbox' | 'manual' | 'emulator'

export type Kind = 'game' | 'app' | 'site'

export interface Item {
  id: string
  name: string
  kind?: Kind
  source: Source
  console?: string
  hue: number
  favorite?: boolean
  /** Last use, in seconds since 1970, and total time of the sessions. */
  last?: number
  seconds?: number
  /** Opened by the launcher and running now. */
  running?: boolean
  /** Asked to open a moment ago, and not seen running yet. */
  starting?: boolean
  /** Icon URL, used when there is no cover. */
  icon?: string
  /** Local cover URL, already converted for the app window. */
  cover?: string
  hidden?: boolean
  /** No longer installed. In a game with copies, applies to all of them. */
  missing?: boolean
  /** In the store account, but never installed in this library. */
  owned?: boolean
  /** The same game in other stores. */
  copies?: Item[]
  /** There are copies, but this one, the main, left the PC. */
  gone?: boolean
  genres?: string[]
  developers?: string[]
  year?: number
  /** When it joined the library, if after the first scan. */
  added?: number
  /** The person's cover badge and fields. */
  badge?: string
  color?: string
  fields?: [string, string][]
  status?: Status
  /** When it was beaten, in seconds since 1970. */
  finished?: number
}

/** The store can install this game from the launcher. */
export const canInstall = (item: Item) => !!item.missing && /^(steam|epic):/.test(item.id)

export type Status = 'backlog' | 'playing' | 'beaten' | 'dropped'

export const STATUS_LABEL: Record<Status, string> = {
  backlog: t('Backlog'),
  playing: t('Playing'),
  beaten: t('Beaten'),
  dropped: t('Dropped'),
}

export const SOURCE_LABEL: Record<Source, string> = {
  steam: 'Steam',
  epic: 'Epic',
  riot: 'Riot',
  xbox: 'Xbox',
  manual: t('Shortcuts'),
  emulator: t('Emulators'),
}

// Sample data for opening the interface in a browser, outside the app.
export const ITEMS: Item[] = [
  { id: 'steam:570', name: 'Dota 2', source: 'steam', hue: 8, favorite: true },
  { id: 'steam:730', name: 'Counter-Strike 2', source: 'steam', hue: 38 },
  { id: 'steam:1245620', name: 'Elden Ring', source: 'steam', hue: 45 },
  { id: 'steam:1091500', name: 'Cyberpunk 2077', source: 'steam', hue: 58 },
  { id: 'riot:valorant', name: 'VALORANT', source: 'riot', hue: 350, favorite: true },
  { id: 'riot:lol', name: 'League of Legends', source: 'riot', hue: 215 },
  { id: 'xbox:forza', name: 'Forza Horizon 5', source: 'xbox', hue: 130 },
  { id: 'epic:fortnite', name: 'Fortnite', source: 'epic', hue: 265 },
  { id: 'manual:obs', name: 'OBS Studio', source: 'manual', hue: 195 },
  { id: 'emu:mario', name: 'Super Mario World', source: 'emulator', console: 'SNES', hue: 0 },
  { id: 'emu:zelda', name: 'The Legend of Zelda', source: 'emulator', console: 'NES', hue: 100 },
  { id: 'emu:ff7', name: 'Final Fantasy VII', source: 'emulator', console: 'PS1', hue: 225 },
  { id: 'emu:sonic', name: 'Sonic the Hedgehog', source: 'emulator', console: 'Mega Drive', hue: 210 },
]

