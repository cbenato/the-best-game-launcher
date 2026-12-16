import { useEffect, useRef, useState } from 'react'
import { fileUrl, getBackdrops } from './api'
import type { Item } from './data'
import { itemAt } from './ItemMenu'
import type { Look } from './prefs'
import { heroOf } from './useDetails'

const EVERY = 30_000

/** Waits for the selection to settle before changing the art. */
const SETTLE = 180

/** The art of the focused or hovered game, behind everything. */
function Selected({ items }: { items: Item[] }) {
  const [arts, setArts] = useState<string[]>([])
  const now = useRef(items)
  useEffect(() => {
    now.current = items
  })
  useEffect(() => {
    let timer = 0
    let wanted = ''
    const show = (id?: string) => {
      const item = now.current.find((i) => i.id === id)
      if (!item || item.id === wanted) return
      wanted = item.id
      clearTimeout(timer)
      timer = window.setTimeout(async () => {
        const src = await heroOf(item)
        // Without art, the previous one stays. Only the last two remain on screen, to fade into each other.
        if (src && wanted === item.id) setArts((all) => [...all.filter((a) => a !== src), src].slice(-2))
      }, SETTLE)
    }
    const listen = (e: Event) => show(itemAt(e.target as Element)?.id)
    const recent = [...now.current].sort((a, b) => (b.last ?? 0) - (a.last ?? 0))[0]
    show(recent?.id)
    window.addEventListener('focusin', listen)
    window.addEventListener('mouseover', listen)
    return () => {
      clearTimeout(timer)
      window.removeEventListener('focusin', listen)
      window.removeEventListener('mouseover', listen)
    }
  }, [items.length])
  return (
    <div className="window-backdrop big" aria-hidden="true">
      {arts.map((src, n) => <img key={src} src={src} alt="" className={n === arts.length - 1 ? 'on' : ''} />)}
    </div>
  )
}

/** Window background: own image or the games' art, changing gradually. */
export default function Backdrop({ look, items }: { look: Look; items: Item[] }) {
  const [arts, setArts] = useState<string[]>([])
  const [at, setAt] = useState(0)
  const slideshow = look.backdrop === 'slideshow' && !look.contrast
  // Favorites and recent ones first. As text, it only changes when the order changes.
  const rank = (i: Item) => (i.favorite ? 1e12 : 0) + (i.last ?? 0)
  const ids = slideshow ? [...items].sort((a, b) => rank(b) - rank(a)).map((i) => i.id).join('\n') : ''

  useEffect(() => {
    if (!ids) return
    let live = true
    // If it fails, the background color stays.
    getBackdrops(ids.split('\n')).then((a) => live && setArts(a), () => {})
    return () => {
      live = false
    }
  }, [ids])

  useEffect(() => {
    if (!slideshow || arts.length < 2) return
    const timer = setInterval(() => document.hasFocus() && setAt((n) => n + 1), EVERY)
    return () => clearInterval(timer)
  }, [slideshow, arts])

  if (look.contrast || look.backdrop === 'none') return null
  if (look.backdrop === 'selected') return <Selected items={items} />
  const shown = slideshow ? arts : look.image ? [fileUrl(look.image)] : []
  return (
    <div className="window-backdrop" aria-hidden="true">
      {shown.map((src, n) => <img key={src} src={src} alt="" className={n === at % shown.length ? 'on' : ''} />)}
    </div>
  )
}
