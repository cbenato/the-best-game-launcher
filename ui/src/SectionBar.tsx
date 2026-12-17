import { useLayoutEffect, useRef, useState } from 'react'
import type { Section } from './library'

interface Props {
  sections: { id: Section; label: string; count?: number }[]
  current: Section
  onPick: (s: Section) => void
  /** Drops the first section in the second one's place. */
  onMove: (from: Section, to: Section) => void
}

const THRESHOLD = 8

/** Sections at the top. Dragging changes the order; a click still selects. */
export default function SectionBar({ sections, current, onPick, onMove }: Props) {
  const start = useRef<{ id: Section; x: number; moved: boolean }>(undefined)
  const [drag, setDrag] = useState<{ from: Section; over: Section }>()
  const bar = useRef<HTMLElement>(null)
  const pill = useRef<HTMLElement>(null)
  // The current section's background slides to the next one.
  useLayoutEffect(() => {
    if (!bar.current) return
    const place = () => {
      const on = bar.current?.querySelector<HTMLElement>('.on')
      if (!pill.current) return
      pill.current.hidden = !on
      if (on) Object.assign(pill.current.style, { transform: `translate(${on.offsetLeft}px, ${on.offsetTop}px)`, width: `${on.offsetWidth}px`, height: `${on.offsetHeight}px` })
    }
    place()
    const watch = new ResizeObserver(place)
    for (const button of bar.current.children) if (button !== pill.current) watch.observe(button)
    return () => watch.disconnect()
  }, [current, sections])
  const under = (x: number, y: number) =>
    document.elementsFromPoint(x, y).find((el): el is HTMLElement => el instanceof HTMLElement && el.dataset.section !== undefined)?.dataset.section as Section | undefined
  return (
    <nav className="sections" ref={bar}>
      <i className="pill" ref={pill} />
      {sections.map((s) => (
        <button
          key={s.id}
          data-section={s.id} data-choose
          className={[current === s.id && 'on', drag?.from === s.id && 'dragging', drag && drag.over === s.id && drag.from !== s.id && 'over'].filter(Boolean).join(' ')}
          onPointerDown={(e) => {
            if (e.button === 0) start.current = { id: s.id, x: e.clientX, moved: false }
          }}
          onPointerMove={(e) => {
            const from = start.current
            if (!from || (!from.moved && Math.abs(e.clientX - from.x) < THRESHOLD)) return
            if (!from.moved) e.currentTarget.setPointerCapture(e.pointerId)
            from.moved = true
            const over = under(e.clientX, e.clientY)
            if (over) setDrag({ from: from.id, over })
          }}
          onPointerUp={() => {
            if (drag && drag.from !== drag.over) onMove(drag.from, drag.over)
            setDrag(undefined)
          }}
          onPointerCancel={() => {
            start.current = undefined
            setDrag(undefined)
          }}
          onClick={() => {
            const dragged = start.current?.moved
            start.current = undefined
            if (!dragged) onPick(s.id)
          }}
        >
          {s.label}
          {s.count !== undefined && <small>{s.count}</small>}
        </button>
      ))}
    </nav>
  )
}
