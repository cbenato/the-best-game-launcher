import { useEffect, useState, type HTMLAttributes, type ReactNode } from 'react'

/** A little longer than the CSS transition. */
const FADE = 220

interface Props {
  /** What is on screen. When it changes, the previous one fades while the new one appears. */
  id: string
  className?: string
  /** Attributes of each layer; the one leaving gets `false`. */
  layer?: (current: boolean) => HTMLAttributes<HTMLDivElement> & { [data: `data-${string}`]: unknown }
  children: (id: string) => ReactNode
}

/** Swaps the content with overlapping layers, by opacity only: nothing changes size. */
export default function Crossfade({ id, className = '', layer, children }: Props) {
  const [ids, setIds] = useState([id])
  if (!ids.includes(id)) setIds([...ids, id])
  useEffect(() => {
    const timer = setTimeout(() => setIds([id]), FADE)
    return () => clearTimeout(timer)
  }, [id])
  return (
    <div className={`fade ${className}`}>
      {ids.map((i) => (
        <div key={i} inert={i !== id} {...layer?.(i === id)}>{children(i)}</div>
      ))}
    </div>
  )
}

const PLAIN = 'color:'

/** A game's art. Without an image, the cover color stays, and the area remains the same. */
export function Art({ src, hue, className }: { src?: string | null; hue: number; className: string }) {
  return (
    <Crossfade id={src ?? PLAIN + hue} className={className}>
      {(id) => (id.startsWith(PLAIN) ? <i className="plain-art" style={{ ['--hue' as string]: id.slice(PLAIN.length) }} /> : <img src={id} alt="" decoding="sync" />)}
    </Crossfade>
  )
}
