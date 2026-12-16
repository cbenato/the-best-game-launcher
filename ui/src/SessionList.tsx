import { useState } from 'react'
import Button from './Button'
import { deleteSession, saveSession, type Session } from './api'
import { ago, duration } from './format'
import { locale, t } from './i18n'

interface Props {
  sessions: Session[]
  /** Game name on each line; without it, the list is of a single game. */
  nameOf?: (id: string) => string
  /** Allows adding a session to this item. */
  addTo?: string
  running?: string[]
  onError: (e: unknown) => void
}

const local = (seconds: number) => {
  const d = new Date(seconds * 1000)
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16)
}

function Editor({ session, onDone, onError }: { session: Session; onDone: () => void; onError: (e: unknown) => void }) {
  const [when, setWhen] = useState(local(session.started))
  const [minutes, setMinutes] = useState(String(Math.round(session.seconds / 60)))
  const [confirming, setConfirming] = useState(false)
  const run = (action: Promise<void>) => action.then(onDone, onError)
  return (
    <form
      className="field session-editor"
      onSubmit={(e) => {
        e.preventDefault()
        // Without touching the minutes, the measured seconds stay.
        const seconds = Number(minutes) === Math.round(session.seconds / 60) ? session.seconds : Number(minutes) * 60
        run(saveSession({ ...session, started: new Date(when).getTime() / 1000, seconds: Math.round(seconds) }))
      }}
    >
      <label>{t('Start ')}<input type="datetime-local" required value={when} onChange={(e) => setWhen(e.target.value)} /></label>
      <label>{t('Minutes ')}<input type="number" required min="0" max="10080" value={minutes} onChange={(e) => setMinutes(e.target.value)} /></label>
      <Button type="submit" variant="primary">{t('Save')}</Button>
      <Button variant="subtle" onClick={onDone}>{t('Cancel')}</Button>
      {session.id > 0 && (
        <Button icon="trash" variant={confirming ? 'confirm' : 'danger'} onClick={() => (confirming ? run(deleteSession(session.id)) : setConfirming(true))}>
          {confirming ? t('Confirm deletion') : t('Delete')}
        </Button>
      )}
    </form>
  )
}

/** Session timeline, with manual correction. */
export default function SessionList({ sessions, nameOf, addTo, running = [], onError }: Props) {
  const [editing, setEditing] = useState<number>()
  const close = () => setEditing(undefined)
  // The session of an open game is still being counted.
  const open = new Set(running.map((id) => sessions.find((s) => s.item_id === id)?.id))
  return (
    <>
      <ul className="sessions">
        {sessions.map((s) => (
          <li key={s.id}>
            {editing === s.id ? (
              <Editor session={s} onDone={close} onError={onError} />
            ) : (
              <>
                <span title={new Date(s.started * 1000).toLocaleString(locale)}>
                  {nameOf && <b>{nameOf(s.item_id)}</b>} {ago(s.started)}
                </span>
                <span>{open.has(s.id) ? t('Running now') : s.seconds ? duration(s.seconds) : t('Time not tracked')}</span>
                {!open.has(s.id) && <Button size="s" icon="edit" variant="subtle" onClick={() => setEditing(s.id)}>{t('Fix')}</Button>}
              </>
            )}
          </li>
        ))}
      </ul>
      {addTo && (editing === 0 ? (
        <Editor session={{ id: 0, item_id: addTo, started: Math.floor(Date.now() / 1000) - 3600, seconds: 3600 }} onDone={close} onError={onError} />
      ) : (
        <div className="actions"><Button icon="add" onClick={() => setEditing(0)}>{t('Add session')}</Button></div>
      ))}
    </>
  )
}
