import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import { DialogHead } from './Back'
import { addFound, findGames, type FoundGame } from './api'
import { t, translateCore } from './i18n'

interface Props {
  onClose: () => void
  /** How many games joined the library. */
  onAdd: (count: number) => void
}

/** Games found on the PC that are not in the library yet. */
export default function FoundGames({ onClose, onAdd }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [games, setGames] = useState<FoundGame[]>()
  const [chosen, setChosen] = useState<Set<string>>(new Set())
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    dialog.current?.showModal()
    findGames().then(
      (found) => {
        setGames(found)
        setChosen(new Set(found.filter((g) => g.confident).map((g) => g.id)))
      },
      (e) => {
        setGames([])
        setMessage(String(e))
      },
    )
  }, [])

  const toggle = (id: string) =>
    setChosen((old) => {
      const next = new Set(old)
      if (!next.delete(id)) next.add(id)
      return next
    })

  const add = async () => {
    setBusy(true)
    try {
      onAdd(await addFound([...chosen]))
      dialog.current?.close()
    } catch (e) {
      setMessage(String(e))
      setBusy(false)
    }
  }

  const list = (title: string, hint: string, rows: FoundGame[]) =>
    rows.length > 0 && (
      <>
        <h3>{title}</h3>
        {hint && <p>{hint}</p>}
        <ul className="rows">
          {rows.map((g) => (
            <li key={g.id}>
              <label>
                <input type="checkbox" checked={chosen.has(g.id)} onChange={() => toggle(g.id)} />
                <span>
                  {g.name}
                  <small>{translateCore(g.detail)}</small>
                </span>
              </label>
            </li>
          ))}
        </ul>
      </>
    )

  return (
    <dialog ref={dialog} className="settings" onClose={onClose}>
      <DialogHead title={t('Games found')} onBack={() => dialog.current?.close()} />
      {!games && <p>{t('Looking on this computer…')}</p>}
      {games?.length === 0 && !message && <p>{t('No new games. Everything found is already in the library.')}</p>}
      {games && list(t('Installed'), '', games.filter((g) => g.installed))}
      {games &&
        list(
          t('Not installed#section'),
          t('Only the shortcut is left. Opening it should offer to install the game.'),
          games.filter((g) => !g.installed),
        )}
      <p role="status">{message}</p>
      <div className="actions end">
        {games && games.length > 0 && (
          <Button variant="primary" icon="add" busy={busy} disabled={chosen.size === 0} onClick={add}>
            {t('Add ({0})', chosen.size)}
          </Button>
        )}
      </div>
    </dialog>
  )
}
