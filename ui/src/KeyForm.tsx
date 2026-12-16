import { useEffect, useState } from 'react'
import Button from './Button'
import { t } from './i18n'

/** A service's key. It goes straight to the Windows vault and never comes back to the screen. */
export default function KeyForm({ id, user, label, help, has, save, onChange }: {
  id: string
  /** Name of the first field, for services that ask for two. */
  user?: string
  label: string
  help: string
  has: () => Promise<boolean>
  /** Checks and stores; empty text deletes the current one. */
  save: (key: string, user: string) => Promise<void>
  onChange: () => void
}) {
  const [saved, setSaved] = useState(false)
  const [key, setKey] = useState('')
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  useEffect(() => {
    has().then(setSaved, () => {})
  }, [has])
  const store = async (value: string) => {
    setBusy(true)
    setMessage('')
    try {
      await save(value, value && name.trim())
      setKey('')
      setName('')
      setSaved(value !== '')
      setMessage(value ? t('Key checked and saved.') : t('Key deleted.'))
      onChange()
    } catch (e) {
      setMessage(String(e))
    } finally {
      setBusy(false)
    }
  }
  const ready = key.trim() !== '' && (!user || name.trim() !== '')
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        e.stopPropagation()
        if (ready) store(key.trim())
      }}
    >
      <label htmlFor={user ? `${id}-user` : id}>{label}</label>
      <p>{help}</p>
      {user && <input id={`${id}-user`} aria-label={user} autoComplete="off" spellCheck={false} placeholder={user} value={name} onChange={(e) => setName(e.target.value)} />}
      <input id={id} aria-label={user && 'Client Secret'} type="password" autoComplete="off" placeholder={saved ? t('Key saved. Paste another to replace it') : user ? 'Client Secret' : t('Paste the key here')} value={key} onChange={(e) => setKey(e.target.value)} />
      <div className="actions">
        <Button type="submit" variant="primary" icon="save" busy={busy} disabled={!ready}>{t('Save key')}</Button>
        {saved && <Button icon="trash" variant="danger" disabled={busy} onClick={() => store('')}>{t('Delete key')}</Button>}
      </div>
      <p role="status">{message}</p>
    </form>
  )
}
