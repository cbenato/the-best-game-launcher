import { locale, t } from './i18n.ts'
const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()

/** Date in seconds since 1970: "today", "yesterday", "3 days ago" or the date. */
export function ago(seconds: number, now = new Date()): string {
  const date = new Date(seconds * 1000)
  const days = Math.round((day(now) - day(date)) / 86_400_000)
  return days < 7 ? relative.format(-days, 'day') : date.toLocaleDateString(locale)
}

export function duration(seconds: number): string {
  const minutes = Math.round(seconds / 60)
  if (minutes < 1) return t('less than 1 min')
  if (minutes < 60) return `${minutes} min`
  const rest = minutes % 60
  return rest ? t('{0} h {1} min', Math.floor(minutes / 60), rest) : `${minutes / 60} h`
}

/** Hours the way the site shows them: halves under 50 hours, whole hours above. */
export function hours(seconds: number): string {
  if (!seconds) return '–'
  const h = seconds / 3600
  const rounded = h < 50 ? Math.round(h * 2) / 2 : Math.round(h)
  if (rounded < 1) return `${Math.max(1, Math.round(seconds / 60))} min`
  return `${Number.isInteger(rounded) ? rounded : `${Math.floor(rounded)}½`} h`
}

export function size(bytes: number): string {
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${value.toLocaleString(locale, { maximumFractionDigits: value < 10 ? 1 : 0 })} ${units[unit]}`
}
