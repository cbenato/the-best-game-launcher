import { t } from './i18n.ts'
// Appearance and screen preferences. Everything becomes a CSS variable, applied right away.

import type { Group, Section } from './library'

export interface Look {
  theme: 'dark' | 'light' | 'custom'
  /** Background of the custom theme. The text color comes from it. */
  color: string
  accent: string
  contrast: boolean
  font: 'default' | 'narrow' | 'legible'
  size: number
  density: 'compact' | 'normal' | 'large'
  corners: 'square' | 'soft' | 'round'
  shadow: boolean
  titles: boolean
  backdrop: 'none' | 'image' | 'slideshow' | 'selected'
  /** Path of the custom image, already blurred by the core. */
  image: string | null
  motion: 'full' | 'reduced' | 'off'
  /** Video preview when stopping on a game. */
  trailers: boolean
  /** Installed theme in use: the name of its folder. */
  pack: string | null
}

export type Sort = 'name' | 'last' | 'time' | 'added'
export type View = 'grid' | 'focus'

export const FIELDS = {
  description: t('Description'),
  shots: t('Screenshots'),
  facts: t('Game info'),
  status: t('Status'),
  collections: t('Collections'),
  achievements: t('Achievements'),
  notes: t('Notes and journal'),
  adjust: t('Time to beat, programs and saves'),
  copies: t('In other stores'),
  related: t('Similar games'),
  history: t('History'),
}
export type Field = keyof typeof FIELDS

/** A combination of section, filter, search and order to open with one click. */
export interface SavedView {
  name: string
  section: Section
  filter: string | number
  query: string
  console: string
  view: View
  sort: Sort
  group: Group
}

export interface Prefs {
  /** The look from before the theme, to restore when turning it off. */
  beforeTheme?: Look
  /** Last new version already announced. */
  told: string
  /** The first setup was already seen. */
  setup: boolean
  /** Idle minutes until the screen saver; 0 turns it off. */
  saver: number
  /** Hidden items stay in the grid, dimmed. */
  showHidden: boolean
  /** Streaming services taken off the home screen. */
  hiddenApps: string[]
  views: SavedView[]
  look: Look
  profiles: { name: string; look: Look }[]
  view: View
  sort: Sort
  /** Each section's own view and order. Without a value, the general one applies. */
  sections: Partial<Record<Section, { view?: View; sort?: Sort; group?: Group }>>
  order: Section[]
  hiddenSections: Section[]
  /** Last open section. */
  section: Section
  /** Games pinned to the top bar. */
  pins: string[]
  /** Parts of the game page the person hid. */
  hiddenFields: Field[]
  /** How many games to beat in the year. */
  goal: number
  tv: TvPrefs
}

/** Live TV: how to play and where the person was. */
export interface TvPrefs {
  /** Less buffer starts faster; more survives an unsteady connection. */
  buffer: 'fast' | 'balanced' | 'stable'
  /** How Xtream channels are asked for: `ts` starts faster than `m3u8`. */
  format: 'ts' | 'm3u8'
  volume: number
  /** Opening TV goes back to the last channel. */
  resume: boolean
  last: string | null
  /** Group on screen: `all`, `favorites`, `recent` or `source:group`. */
  group: string
}

export const defaultTv: TvPrefs = { buffer: 'balanced', format: 'ts', volume: 100, resume: false, last: null, group: 'all' }

export const defaultLook: Look = {
  theme: 'dark',
  color: '#1b1430',
  accent: '#3b4cff',
  contrast: false,
  font: 'default',
  size: 1,
  density: 'normal',
  corners: 'soft',
  shadow: true,
  titles: true,
  backdrop: 'none',
  image: null,
  motion: 'full',
  trailers: true,
  pack: null,
}

/** Values a theme can change. The rest, like the background image, belongs to the person. */
const THEME_LOOK: { [K in keyof Look]?: (value: unknown) => boolean } = {
  theme: (v) => ['dark', 'light', 'custom'].includes(v as string),
  color: isColor,
  accent: isColor,
  font: (v) => ['default', 'narrow', 'legible'].includes(v as string),
  density: (v) => ['compact', 'normal', 'large'].includes(v as string),
  corners: (v) => ['square', 'soft', 'round'].includes(v as string),
  backdrop: (v) => ['none', 'slideshow', 'selected'].includes(v as string),
  shadow: (v) => typeof v === 'boolean',
  titles: (v) => typeof v === 'boolean',
}
function isColor(v: unknown) {
  return typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v)
}

/** Only a theme's valid options: the file may contain anything. */
export function themeLook(raw: unknown): Partial<Look> {
  const given = Object.entries((raw ?? {}) as Record<string, unknown>)
  return Object.fromEntries(given.filter(([key, value]) => Object.hasOwn(THEME_LOOK, key) && THEME_LOOK[key as keyof Look]?.(value)))
}

/** A theme's sheet: images and fonts only from its folder, nothing from the internet. */
export function themeCss(css: string, file: (name: string) => string): string {
  return css
    .replace(/\/\*[\s\S]*?\*\//g, '')
    // Letters written as codes would hide an address; symbols, as in content, stay.
    .replace(/\\(?=[g-z]|0*(?:4[1-9a-f]|5[0-9a]|6[1-9a-f]|7[0-9a])(?![0-9a-f]))/gi, '')
    .replace(/@import[^;]*;?/gi, '')
    .replace(/(?:-webkit-)?image-set\(/gi, 'invalid(')
    .replace(/url\(\s*(["']?)([\s\S]*?)\1\s*\)/gi, (_, _quote, target: string) =>
      /^data:(image|font)\//i.test(target) ? `url("${target.replace(/["\\\n]/g, '')}")` : /^[^/\\:"?#%]+\.(png|jpe?g|webp|woff2)$/i.test(target) ? `url("${file(target)}")` : 'none',
    )
}

export const defaultPrefs: Prefs = { told: '', setup: false, saver: 10, showHidden: false, hiddenApps: [], views: [], look: defaultLook, profiles: [], view: 'grid', sort: 'name', sections: {}, order: [], hiddenSections: [], section: 'home', pins: [], hiddenFields: [], goal: 12, tv: defaultTv }

/** Reads what was saved, filling in with the default whatever is missing or comes from an old version. */
export function readPrefs(json: string | null): Prefs {
  try {
    const saved = JSON.parse(json ?? '{}') as Partial<Prefs>
    return {
      ...defaultPrefs,
      ...saved,
      // Whoever already used the launcher does not need the wizard.
      setup: saved.setup ?? json !== null,
      look: { ...defaultLook, ...saved.look },
      tv: { ...defaultTv, ...saved.tv },
      profiles: (saved.profiles ?? []).map((p) => ({ name: p.name, look: { ...defaultLook, ...p.look } })),
    }
  } catch {
    return defaultPrefs
  }
}

const FONTS = {
  default: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif",
  narrow: "Bahnschrift, 'Segoe UI', sans-serif",
  legible: "Verdana, 'Segoe UI', sans-serif",
}
const CARD = { compact: '10.3rem', normal: '13.6rem', large: '18.6rem' }
const RADIUS = { square: '0px', soft: '12px', round: '24px' }

/** WCAG relative luminance, from 0 (black) to 1 (white). */
export function luminance(hex: string): number {
  const part = (i: number) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
}

/** Black or white, whichever contrasts more with the color. */
export const readable = (hex: string) => (luminance(hex) > 0.179 ? '#000000' : '#ffffff')

/** CSS variables of an appearance. */
export function variables(look: Look): Record<string, string> {
  const base = { dark: '#0e0f13', light: '#f3f4f7', custom: look.color }[look.theme]
  const light = readable(base) === '#000000'
  const bg = look.contrast ? (light ? '#ffffff' : '#000000') : base
  return {
    '--bg': bg,
    '--text': look.contrast ? readable(bg) : light ? '#14161d' : '#e8e9ee',
    '--accent': look.accent,
    '--on-accent': readable(look.accent),
    '--font': FONTS[look.font],
    '--scale': String(look.size),
    '--card': CARD[look.density],
    '--radius': RADIUS[look.corners],
  }
}

export function applyLook(look: Look) {
  const root = document.documentElement
  for (const [name, value] of Object.entries(variables(look))) root.style.setProperty(name, value)
  root.style.colorScheme = readable(variables(look)['--bg']) === '#000000' ? 'light' : 'dark'
  root.classList.toggle('contrast', look.contrast)
  root.classList.toggle('no-shadow', !look.shadow)
  root.classList.toggle('no-titles', !look.titles)
  root.classList.toggle('no-trailers', !look.trailers)
  // The Windows request for less motion applies even with full animations.
  const calm = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  root.classList.toggle('motion-reduced', look.motion === 'reduced' || (look.motion === 'full' && calm))
  root.classList.toggle('motion-off', look.motion === 'off')
}
