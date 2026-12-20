import { useState, type CSSProperties } from 'react'

/**
 * Bar that can be clicked or dragged, for the song and the volume.
 * Arrows and the controller skip it: next to it there are always buttons that do the same step by step.
 */
export default function Bar({ label, value, max, text, live, disabled, onSet }: {
  label: string
  value: number
  max: number
  /** The value in words, for the tooltip and the screen reader. */
  text: (value: number) => string
  /** Applies while dragging, not only at the end. */
  live?: boolean
  disabled?: boolean
  onSet: (value: number) => Promise<unknown>
}) {
  /** While the person drags, what arrives from outside waits. */
  const [own, setOwn] = useState<number>()
  const now = own ?? value
  return (
    <input
      type="range"
      className="song-bar"
      tabIndex={-1}
      min={0}
      max={max}
      value={now}
      disabled={disabled}
      aria-label={label}
      aria-valuetext={text(now)}
      title={text(now)}
      style={{ '--at': `${max > 0 ? (now / max) * 100 : 0}%` } as CSSProperties}
      onChange={(e) => {
        const next = Number(e.target.value)
        setOwn(next)
        if (live) onSet(next)
      }}
      onPointerUp={(e) => onSet(Number(e.currentTarget.value)).finally(() => setOwn(undefined))}
      onPointerCancel={() => setOwn(undefined)}
    />
  )
}
