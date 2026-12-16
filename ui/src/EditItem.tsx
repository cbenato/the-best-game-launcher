import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import { editItem, getEdit, pickFile, type Edit } from './api'
import type { Item } from './data'
import { t } from './i18n'

/** Custom name and cover for a detected item. */
export default function EditItem({ item, onClose, onChange }: { item: Item; onClose: () => void; onChange: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [edit, setEdit] = useState<Edit>({ name: null, cover: null })
  const [message, setMessage] = useState('')
  const fail = (e: unknown) => setMessage(String(e))

  useEffect(() => {
    dialog.current?.showModal()
    getEdit(item.id).then(setEdit, (e) => setMessage(String(e)))
  }, [item.id])

  const save = async (value: Edit) => {
    try {
      await editItem(item.id, value)
      onChange()
      dialog.current?.close()
    } catch (e) {
      fail(e)
    }
  }

  return (
    <dialog ref={dialog} className="settings shortcut" onClose={onClose}>
      <h2>{t('Edit ')}{item.name}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          save(edit)
        }}
      >
        <label htmlFor="e-name">{t('Name')}</label>
        <input id="e-name" placeholder={item.name} value={edit.name ?? ''} onChange={(e) => setEdit({ ...edit, name: e.target.value || null })} />
        <label htmlFor="e-cover">{t('Cover')}</label>
        <div className="field">
          <input id="e-cover" readOnly value={edit.cover?.split(/[\\/]/).at(-1) ?? ''} placeholder={t('The cover the launcher found')} />
          <Button icon="folder" onClick={() => pickFile('image').then((cover) => cover && setEdit((old) => ({ ...old, cover })), fail)}>
            {t('Browse')}
          </Button>
        </div>
        <p role="status">{message}</p>
        <div className="actions end">
          {(edit.name || edit.cover) && (
            <Button icon="undo" variant="subtle" className="left" onClick={() => save({ name: null, cover: null })}>{t('Back to the original')}</Button>
          )}
          <Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button>
          <Button type="submit" variant="primary">{t('Save')}</Button>
        </div>
      </form>
    </dialog>
  )
}
