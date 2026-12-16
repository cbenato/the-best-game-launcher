import { pt } from './pt.ts'

/** Interface language. Lives in the WebView so the first screen is already right; changing it reloads the window. */
export type Language = 'en' | 'pt-BR'
const KEY = 'language'
const inWindow = typeof window !== 'undefined'

export const language: Language = inWindow && window.localStorage.getItem(KEY) === 'pt-BR' ? 'pt-BR' : 'en'
export const locale = language === 'en' ? 'en-US' : 'pt-BR'
if (inWindow) document.documentElement.lang = locale

export function setLanguage(value: Language) {
  window.localStorage.setItem(KEY, value)
  if (value !== language) window.location.reload()
}

const fill = (text: string, values: unknown[]) => text.replace(/\{(\d)\}/g, (_, n) => String(values[n]))

/** The text in the chosen language. The key is the English text itself; `{0}` marks each value, and `#word` is not shown. */
export const t = (text: string, ...values: unknown[]) => fill((language === 'pt-BR' && pt[text]) || text.replace(/#\w+$/, ''), values)

const escape = (s: string) => s.replace(/[.*+?^$()|[\]\\]/g, '\\$&')
let patterns: [RegExp, string][] | undefined

/** Message the core already built in English, with names and paths in the middle. */
export function translateCore(message: string, dictionary = language === 'pt-BR' ? pt : undefined): string {
  if (!dictionary) return message
  if (dictionary[message]) return dictionary[message]
  patterns ??= Object.entries(dictionary)
    // A template with only gaps and punctuation would match anything.
    .filter(([key]) => /\{\d\}/.test(key) && key.replace(/\{\d\}|\W/g, '').length > 6)
    .map(([key, text]) => [new RegExp(`^${escape(key).replace(/\{\d\}/g, '(.*)')}$`, 's'), reorder(key, text)])
  for (const [pattern, text] of patterns) {
    const found = message.match(pattern)
    if (found) return fill(text, found.slice(1))
  }
  return message
}

/** Numbers the gaps in the order they appear in the key, which is the order the pattern finds them. */
function reorder(key: string, text: string) {
  const order = [...key.matchAll(/\{(\d)\}/g)].map((m) => m[1])
  return text.replace(/\{(\d)\}/g, (_, n) => `{${order.indexOf(n)}}`)
}
