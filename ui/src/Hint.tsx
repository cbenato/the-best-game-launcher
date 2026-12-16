import { useSyncExternalStore } from 'react'
import { inputKind, onInputKind, type InputKind } from './nav'

export type PadButton = 'a' | 'b' | 'x' | 'y' | 'view' | 'start' | 'stick' | 'sections'

const GLYPHS: Record<Exclude<InputKind, 'mouse'>, Record<PadButton, string>> = {
  xbox: { a: 'A', b: 'B', x: 'X', y: 'Y', view: 'View', start: 'Menu', stick: 'LS', sections: 'LB RB' },
  playstation: { a: '✕', b: '○', x: '□', y: '△', view: 'Create', start: 'Options', stick: 'L3', sections: 'L1 R1' },
  keys: { a: 'Enter', b: 'Esc', x: 'Menu', y: 'I', view: '/', start: 'F11', stick: 'R', sections: 'PgUp PgDn' },
}

/** What the person is using now: mouse, keyboard or a controller. */
export const useInputKind = () => useSyncExternalStore(onInputKind, inputKind)

/** The button of the controller in use, or the key. With the mouse, only appears if `always`. */
export default function Hint({ button, always }: { button: PadButton; always?: boolean }) {
  const now = useInputKind()
  const kind = now === 'mouse' ? 'keys' : now
  if (now === 'mouse' && !always) return null
  return (
    <span className="glyphs" data-hint={button} data-kind={kind} aria-hidden="true">
      {GLYPHS[kind][button].split(' ').map((g) => <kbd key={g}>{g}</kbd>)}
    </span>
  )
}

/** Full-screen footer: what each button does. */
export const HintLine = ({ button, children }: { button: PadButton; children: string }) => (
  <span><Hint button={button} always /> {children.trim()}</span>
)
