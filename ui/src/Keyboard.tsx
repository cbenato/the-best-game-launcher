import { useEffect, useRef, useState } from 'react'
import { language, t } from './i18n'

const ROWS = ['1234567890', 'qwertyuiop', language === 'pt-BR' ? 'asdfghjklç' : 'asdfghjkl', 'zxcvbnm.-_']

/** Writes into a React field as if the person had typed. */
function write(field: HTMLInputElement, value: string) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(field, value)
  field.dispatchEvent(new Event('input', { bubbles: true }))
}

/** On-screen keyboard, to search with just the controller. */
export default function Keyboard({ field, onClose }: { field: HTMLInputElement; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [text, setText] = useState(field.value)
  const [upper, setUpper] = useState(false)
  useEffect(() => {
    dialog.current?.showModal()
    dialog.current?.querySelector<HTMLElement>('[data-key=q]')?.focus()
  }, [])
  const set = (value: string) => {
    write(field, value)
    setText(value)
  }
  return (
    <dialog
      ref={dialog}
      className="keyboard"
      aria-label={t('On-screen keyboard')}
      onClose={onClose}
      onKeyDown={(e) => {
        // A real keyboard also works here.
        if (e.ctrlKey || e.altKey || e.metaKey) return
        if (e.key === 'Backspace') set(text.slice(0, -1))
        else if (e.key.length === 1) set(text + e.key)
        else return
        e.preventDefault()
        e.stopPropagation()
      }}
    >
      <p className="typed">{field.type === 'password' ? '•'.repeat(text.length) : text || t('Type with the controller')}</p>
      {ROWS.map((row) => (
        <div key={row}>
          {[...row].map((k) => (
            <button key={k} type="button" data-key={k} onClick={() => set(text + (upper ? k.toUpperCase() : k))}>
              {upper ? k.toUpperCase() : k}
            </button>
          ))}
        </div>
      ))}
      <div className="wide-keys">
        <button type="button" aria-pressed={upper} onClick={() => setUpper(!upper)}>{t('Caps')}</button>
        <button type="button" onClick={() => set(`${text} `)}>{t('Space')}</button>
        <button type="button" onClick={() => set(text.slice(0, -1))}>{t('Delete#key')}</button>
        <button type="button" onClick={() => set('')}>{t('Clear')}</button>
        <button type="button" className="primary" onClick={() => dialog.current?.close()}>{t('Done#keyboard')}</button>
      </div>
    </dialog>
  )
}
