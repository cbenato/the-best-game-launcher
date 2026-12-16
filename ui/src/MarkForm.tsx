import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import { setMark } from './api'
import type { Item } from './data'
import { t } from './i18n'

const COLORS = ['#3b4cff', '#8b5cf6', '#e0457b', '#e5484d', '#f08c00', '#2f9e44', '#0c8599', '#495057']

/** Cover badge and fields the person creates for a game. */
export default function MarkForm({ item, known, onClose, onChange }: {
  item: Item
  /** Fields already used in other games, as suggestions. */
  known: string[]
  onClose: () => void
  onChange: () => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [badge, setBadge] = useState(item.badge ?? '')
  const [color, setColor] = useState(item.color ?? COLORS[0])
  const [fields, setFields] = useState<[string, string][]>([...(item.fields ?? []), ['', '']])
  const [message, setMessage] = useState('')
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  const put = (n: number, at: 0 | 1, value: string) =>
    setFields((all) => {
      const next = all.map((f, i): [string, string] => (i === n ? (at === 0 ? [value, f[1]] : [f[0], value]) : f))
      // There is always an empty line at the end.
      return next.at(-1)?.some(Boolean) ? [...next, ['', '']] : next
    })
  const save = async () => {
    try {
      await setMark(item.id, { badge, color, fields })
      onChange()
      dialog.current?.close()
    } catch (e) {
      setMessage(String(e))
    }
  }
  return (
    <dialog ref={dialog} className="settings shortcut" onClose={onClose}>
      <h2>{t('Badge and fields: {0}', item.name)}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          save()
        }}
      >
        <label htmlFor="m-badge">{t('Cover badge')}</label>
        <input id="m-badge" maxLength={24} placeholder={t('For example: Co-op, VR, 100%')} value={badge} onChange={(e) => setBadge(e.target.value)} />
        <div className="swatches" role="group" aria-label={t('Badge color')}>
          {COLORS.map((c, n) => (
            <button key={c} type="button" aria-label={t('Color {0}', n + 1)} aria-pressed={color === c} className={color === c ? 'on' : ''} style={{ background: c }} onClick={() => setColor(c)} />
          ))}
        </div>
        <h3>{t('Custom fields')}</h3>
        <p>{t('They show up in the game facts and work in search too. Clear the value to remove a field.')}</p>
        <datalist id="m-known">{known.map((k) => <option key={k} value={k} />)}</datalist>
        {fields.map(([name, value], n) => (
          <div key={n} className="field">
            <input aria-label={t('Name of field {0}', n + 1)} placeholder={t('Field')} list="m-known" maxLength={40} value={name} onChange={(e) => put(n, 0, e.target.value)} />
            <input aria-label={t('Value of field {0}', n + 1)} placeholder={t('Value')} maxLength={200} value={value} onChange={(e) => put(n, 1, e.target.value)} />
          </div>
        ))}
        <p role="status">{message}</p>
        <div className="actions end">
          <Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button>
          <Button type="submit" variant="primary">{t('Save')}</Button>
        </div>
      </form>
    </dialog>
  )
}
