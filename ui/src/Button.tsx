import type { ComponentProps, ReactNode } from 'react'
import Icon, { type IconName } from './Icon'
import Hint, { type PadButton } from './Hint'

export interface ButtonProps extends ComponentProps<'button'> {
  /**
   * primary: the main action, one per area. secondary: the others. subtle: smaller actions, no background at rest.
   * danger: deletes something. confirm: the second step, when the click deletes right away.
   */
  variant?: 'primary' | 'secondary' | 'subtle' | 'danger' | 'confirm'
  size?: 's' | 'm' | 'l'
  icon?: IconName
  /** Busy: the icon becomes a waiting sign, and the width does not change. */
  busy?: boolean
  /** The controller button, or the key, that does the same. */
  hint?: PadButton
  /** Icon only: the text becomes the tooltip and the screen reader name. */
  tip?: string
}

/** The launcher's button. Colors and states live in buttons.css. */
export default function Button({ variant = 'secondary', size = 'm', icon, busy, hint, tip, className, disabled, children, ...rest }: ButtonProps) {
  const names = ['btn', variant, size !== 'm' && size, tip && 'only-icon', busy && 'busy', className]
  let mark: ReactNode = icon && <Icon name={icon} />
  if (busy) mark = <i className="spinner" aria-hidden="true" />
  return (
    <button type="button" aria-label={tip} data-tip={tip} aria-busy={busy || undefined} className={names.filter(Boolean).join(' ')} disabled={disabled || busy} {...rest}>
      {mark}
      {children}
      {hint && <Hint button={hint} />}
    </button>
  )
}

/** A choice of one among few options, in a single control. */
export function Choices<T extends string | number>({ label, options, value, onChoose, lang }: {
  label: string
  options: readonly (readonly [T, string])[]
  value: T
  onChoose: (value: T) => void
  /** Each option is written in the language it stands for. */
  lang?: boolean
}) {
  return (
    <div className="option" role="group" aria-label={label}>
      <span>{label}</span>
      <div className="segments">
        {options.map(([v, text]) => (
          <button key={v} type="button" lang={lang ? String(v) : undefined} aria-pressed={value === v} onClick={() => onChoose(v)}>{text}</button>
        ))}
      </div>
    </div>
  )
}
