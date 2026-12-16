import { useEffect, useRef, useState } from 'react'
import { reveal } from './motion'
import { search } from './search'
import { t } from './i18n'

export interface Command {
  name: string
  detail: string
  /** Game id, for the right button. */
  item?: string
  run: () => void
  /** With Shift+Enter, on games. */
  more?: () => void
}

const LIMIT = 12

/** Command palette (Ctrl+K): go anywhere or play, without leaving the keyboard. */
export default function Palette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [query, setQuery] = useState('')
  const [at, setAt] = useState(0)
  const pointed = useRef(false)
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  useEffect(() => {
    const on = dialog.current?.querySelector<HTMLElement>('.on')
    // What is under the mouse is already visible: scrolling would move it away.
    if (on && !pointed.current) reveal(on)
    pointed.current = false
  }, [at])
  const found = search(query, commands).slice(0, LIMIT)
  const run = (command: Command | undefined, more: boolean) => {
    if (!command) return
    // Closes first: the command may open another dialog.
    dialog.current?.close()
    if (more && command.more) command.more()
    else command.run()
  }
  return (
    <dialog ref={dialog} className="palette" aria-label={t('Command palette')} onClose={onClose}>
      <input
        role="combobox"
        aria-expanded
        aria-label={t('Game, section or command')}
        aria-controls="commands"
        aria-activedescendant={found[at] && `command-${at}`}
        placeholder={t('Game, section or command')}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value)
          setAt(0)
        }}
        onKeyDown={(e) => {
          const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
          if (step) setAt((n) => (n + step + found.length) % (found.length || 1))
          else if (e.key === 'Enter') {
            if (!e.repeat) run(found[at], e.shiftKey)
          }
          else return
          e.preventDefault()
          e.stopPropagation()
        }}
      />
      <ul id="commands" role="listbox">
        {found.map((c, n) => (
          <li key={n} onPointerMove={(e) => {
            if (n === at || (!e.movementX && !e.movementY)) return
            pointed.current = true
            setAt(n)
          }} id={`command-${n}`} role="option" aria-selected={n === at}>
            <button data-item={c.item} className={n === at ? 'on' : ''} onClick={(e) => run(c, e.shiftKey)}>
              {c.name} <small>{c.detail}</small>
            </button>
          </li>
        ))}
      </ul>
      {found.length === 0 && <p>{t('Nothing found.#palette')}</p>}
      <p className="muted">{t('Enter plays or opens. Shift+Enter shows the game’s details.')}</p>
    </dialog>
  )
}
