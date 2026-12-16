import { useState, type ReactNode } from 'react'
import { coverUrls } from './api'
import type { Item } from './data'

/** Cover image. With none available, what is underneath stays. */
function CoverImage({ item }: { item: Item }) {
  const [attempt, setAttempt] = useState(0)
  const [loaded, setLoaded] = useState(false)
  const [wide, setWide] = useState(false)
  const src = coverUrls(item)[attempt]
  if (!src) return null
  return (
    <img
      key={src}
      className={[loaded && 'loaded', wide && 'wide'].filter(Boolean).join(' ')}
      src={src}
      alt=""
      loading="lazy"
      onLoad={(e) => {
        // Horizontal boxes, like the Nintendo 64 ones, are shown whole.
        setWide(e.currentTarget.naturalWidth > e.currentTarget.naturalHeight)
        setLoaded(true)
      }}
      onError={() => setAttempt((n) => n + 1)}
    />
  )
}

/** 2:3 cover with the icon or the initial underneath, for when there is no image. */
export default function Cover({ item, children, onClick }: { item: Item; children?: ReactNode; onClick?: () => void }) {
  return (
    <div className="cover" style={{ ['--hue' as string]: item.hue }} onClick={onClick}>
      {item.icon ? <img className="icon" src={item.icon} alt="" /> : <span className="initial">{item.name.slice(0, 1)}</span>}
      <b className="cover-name">{item.name}</b>
      <CoverImage key={`${item.id}|${item.cover}`} item={item} />
      {children}
    </div>
  )
}
