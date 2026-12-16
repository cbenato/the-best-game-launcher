import { useEffect, useRef, useState } from 'react'
import Button, { Choices } from './Button'
import { deleteShortcut, emptyShortcut, getShortcut, pickFile, saveShortcut, type Shortcut } from './api'
import type { Kind } from './data'
import { t } from './i18n'

interface Props {
  /** Id of the item to edit, or `null` to create. */
  itemId: string | null
  /** File dropped on the window, for a new shortcut. */
  file?: string
  onClose: () => void
  onChange: () => void
}

const KINDS: [Kind, string][] = [
  ['game', t('Game')],
  ['app', t('App')],
  ['site', t('Website')],
]

const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? ''

/** Create or edit a manual shortcut. */
export default function ShortcutForm({ itemId, file, onClose, onChange }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [data, setData] = useState<Shortcut>(file ? { ...emptyShortcut, target: file, name: fileName(file).replace(/\.[^.]+$/, '') } : emptyShortcut)
  const [message, setMessage] = useState('')
  const [confirming, setConfirming] = useState(false)

  useEffect(() => {
    dialog.current?.showModal()
    if (itemId) getShortcut(itemId).then(setData, (e) => setMessage(String(e)))
  }, [itemId])

  const set = (change: Partial<Shortcut>) => setData((d) => ({ ...d, ...change }))

  const run = async (action: () => Promise<void>) => {
    try {
      await action()
      onChange()
      dialog.current?.close()
    } catch (e) {
      setMessage(String(e))
    }
  }

  const pick = async (what: 'program' | 'image') => {
    try {
      const path = await pickFile(what)
      if (!path) return
      if (what === 'image') set({ cover: path })
      else setData((d) => ({ ...d, target: path, name: d.name || fileName(path).replace(/\.[^.]+$/, '') }))
    } catch (e) {
      setMessage(String(e))
    }
  }

  return (
    <dialog ref={dialog} className="settings shortcut" onClose={onClose}>
      <h2>{itemId ? t('Edit shortcut') : t('Add shortcut')}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          run(() => saveShortcut(data))
        }}
      >
        <label htmlFor="s-target">{t('File or address')}</label>
        <div className="field">
          <input
            id="s-target"
            placeholder={t('C:\\Games\\game.exe or https://…')}
            value={data.target}
            onChange={(e) => set({ target: e.target.value })}
          />
          <Button icon="folder" onClick={() => pick('program')}>{t('Browse')}</Button>
        </div>
        <label htmlFor="s-name">{t('Name')}</label>
        <input id="s-name" value={data.name} onChange={(e) => set({ name: e.target.value })} />
        <Choices label={t('Type')} options={KINDS} value={data.kind} onChoose={(kind) => set({ kind })} />
        <label htmlFor="s-cover">{t('Cover (optional)')}</label>
        <div className="field">
          <input id="s-cover" readOnly value={data.cover ? fileName(data.cover) : ''} placeholder={t('JPG, PNG or WebP image')} />
          <Button icon="folder" onClick={() => pick('image')}>{t('Browse')}</Button>
          {data.cover && <Button icon="close" variant="subtle" onClick={() => set({ cover: null })}>{t('Remove')}</Button>}
        </div>
        <label htmlFor="s-args">{t('Arguments (optional)')}</label>
        <input id="s-args" value={data.args} onChange={(e) => set({ args: e.target.value })} />
        <label htmlFor="s-cwd">{t('Working folder (optional)')}</label>
        <input
          id="s-cwd"
          placeholder={t('The program’s folder')}
          value={data.cwd}
          onChange={(e) => set({ cwd: e.target.value })}
        />
        <label className="check">
          <input type="checkbox" checked={data.admin} onChange={(e) => set({ admin: e.target.checked })} />
          {t('Run as administrator')}
        </label>
        <p role="status">{message}</p>
        <div className="actions end">
          {itemId && (
            <Button
             
              icon="trash"
              variant={confirming ? 'confirm' : 'danger'}
              onClick={() => (confirming ? run(() => deleteShortcut(itemId)) : setConfirming(true))}
            >
              {confirming ? t('Confirm deletion') : t('Delete shortcut')}
            </Button>
          )}
          <Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button>
          <Button type="submit" variant="primary">{t('Save')}</Button>
        </div>
      </form>
    </dialog>
  )
}
