// Search that ignores accents and punctuation and tolerates small typos.

export const plain = (text: string) =>
  text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()

/** How many letters to replace, add, remove or swap to get from one word to the other. */
function distance(a: string, b: string): number {
  const rows = [Array.from({ length: b.length + 1 }, (_, i) => i)]
  for (let i = 1; i <= a.length; i++) {
    const row = [i]
    for (let j = 1; j <= b.length; j++) {
      const change = a[i - 1] === b[j - 1] ? 0 : 1
      row[j] = Math.min(rows[i - 1][j] + 1, row[j - 1] + 1, rows[i - 1][j - 1] + change)
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        row[j] = Math.min(row[j], rows[i - 2][j - 2] + 1)
      }
    }
    rows.push(row)
  }
  return rows[a.length][b.length]
}

function wordScore(wanted: string, word: string): number {
  if (word === wanted) return 4
  if (word.startsWith(wanted)) return 3
  if (wanted.length > 1 && word.includes(wanted)) return 2
  const allowed = wanted.length >= 8 ? 2 : wanted.length >= 4 ? 1 : 0
  if (!allowed) return 0
  // Also compares with the start of the word: the person may not have finished typing.
  const lengths = [wanted.length - 1, wanted.length, wanted.length + 1, word.length]
  return lengths.some((n) => distance(wanted, word.slice(0, n)) <= allowed) ? 1 : 0
}

/** How well the name matches the search; 0 if some word does not appear. */
export function score(query: string, name: string): number {
  const wanted = plain(query)
  if (!wanted) return 1
  const text = plain(name)
  if (text.startsWith(wanted)) return 100
  const words = text.split(' ')
  const each = wanted.split(' ').map((w) => Math.max(...words.map((word) => wordScore(w, word))))
  if (each.every((s) => s > 0)) return each.reduce((a, b) => a + b, 0) / each.length
  // "counterstrike" finds "Counter-Strike".
  return text.replaceAll(' ', '').includes(wanted.replaceAll(' ', '')) ? 2 : 0
}

/** The badge and custom fields also count, but come after the names. */
const extra = (query: string, item: { badge?: string; fields?: [string, string][] }) =>
  Math.min(0.5, Math.max(0, ...[item.badge ?? '', ...(item.fields ?? []).flatMap(([k, v]) => [v, `${k} ${v}`])].filter(Boolean).map((text) => score(query, text))))

/** Filters and puts the best first, keeping the original order in ties. */
export function search<T extends { name: string; badge?: string; fields?: [string, string][] }>(query: string, items: T[]): T[] {
  if (!plain(query)) return items
  return items
    .map((item) => ({ item, score: score(query, item.name) || extra(query, item) }))
    .filter((r) => r.score > 0)
    .sort((a, b) => b.score - a.score)
    .map((r) => r.item)
}
