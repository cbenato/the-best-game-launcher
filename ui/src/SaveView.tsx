import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import { t } from './i18n'

/** Asks for the view's name. A repeated name replaces the old one. */
export default function SaveView({ names, onSave, onClose }: { names: string[]; onSave: (name: string) => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [name, setName] = useState('')
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  return (
    <dialog ref={dialog} className="settings shortcut" onClose={onClose}>
      <h2>{t('Save view')}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          onSave(name.trim())
          dialog.current?.close()
        }}
      >
        <p>{t('Keeps the current section, filter, search, order, grouping and mode, so you can return with one click.')}</p>
        <label htmlFor="v-name">{t('Name')}</label>
        <input id="v-name" maxLength={30} value={name} onChange={(e) => setName(e.target.value)} />
        <p role="status">{names.includes(name.trim()) && t('A view with this name already exists. It will be replaced.')}</p>
        <div className="actions end">
          <Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button>
          <Button type="submit" variant="primary" disabled={!name.trim()}>{t('Save')}</Button>
        </div>
      </form>
    </dialog>
  )
}
