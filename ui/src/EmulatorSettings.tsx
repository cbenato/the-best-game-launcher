import { useCallback, useEffect, useState } from 'react'
import {
  addEmulatorFolder,
  deleteConsole,
  setConsoleFolder,
  getEmulation,
  pickFile,
  pickFolder,
  removeEmulatorFolder,
  scanEmulators,
  setConsole,
  type ConsoleInfo,
  type Emulation,
} from './api'
import Button from './Button'
import { t } from './i18n'

import ConsoleWizard from './ConsoleWizard'

const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? ''

/** Game folders and emulator of each console. */
export default function EmulatorSettings({ onChange }: { onChange: () => void }) {
  const [data, setData] = useState<Emulation | null>(null)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  /** Wizard open, with the console already chosen or not. */
  const [wizard, setWizard] = useState<{ start?: string }>()
  const [confirming, setConfirming] = useState('')
  const [editing, setEditing] = useState<{ id: string; args: string } | null>(null)

  const load = useCallback(() => getEmulation().then(setData, (e) => setMessage(String(e))), [])
  useEffect(() => {
    load()
  }, [load])

  const run = async (action: () => Promise<unknown>, scan = false) => {
    setBusy(true)
    setMessage(scan ? t('Looking for games and emulators…') : '')
    try {
      await action()
      if (scan) await scanEmulators()
      setMessage('')
      onChange()
    } catch (e) {
      setMessage(String(e))
    } finally {
      await load()
      setBusy(false)
    }
  }

  const pickEmulator = async (c: ConsoleInfo) => {
    const exe = await pickFile('program').catch((e) => void setMessage(String(e)))
    // The old arguments belonged to another emulator.
    if (exe) run(() => setConsole(c.id, exe, null))
  }

  if (!data) return <p>{message}</p>
  return (
    <>
      <h3>{t('Emulators')}</h3>
      <p>{t('Folders where the launcher looks for games and emulators. Nothing in them is changed.')}</p>
      <ul className="rows">
        {data.folders.map((f) => (
          <li key={f}>
            <span>{f}</span>
            <Button icon="close" variant="subtle" disabled={busy} onClick={() => run(() => removeEmulatorFolder(f), true)}>
              {t('Remove')}
            </Button>
          </li>
        ))}
      </ul>
      <div className="actions">
        {data.suggestions.map((f) => (
          <Button key={f} disabled={busy} onClick={() => run(() => addEmulatorFolder(f), true)}>
            {t('Use ')}{f}
          </Button>
        ))}
        <Button icon="folder"
         
          disabled={busy}
          onClick={async () => {
            const path = await pickFolder().catch((e) => void setMessage(String(e)))
            if (path) run(() => addEmulatorFolder(path), true)
          }}
        >
          {t('Add folder')}
        </Button>
        {data.folders.length > 0 && (
          <Button icon="refresh" disabled={busy} onClick={() => run(async () => {}, true)}>
            {t('Look again')}
          </Button>
        )}
      </div>
      <p role="status">{message}</p>
      <div className="actions"><Button icon="add" onClick={() => setWizard({})}>{t('Set up a console')}</Button></div>
      {wizard && (
        <ConsoleWizard
          start={wizard.start}
          onClose={() => setWizard(undefined)}
          onDone={() => {
            load()
            onChange()
          }}
        />
      )}
      <ul className="rows">
        {data.consoles.filter((c) => c.games > 0 || c.custom || c.own || c.folders.length > 0).map((c) => (
          <li key={c.id} className="console">
            <span>
              <b>{c.name}</b> · {c.games === 1 ? t('1 game') : t('{0} games', c.games)}
              <small title={c.emulator ?? ''}>{c.emulator ? fileName(c.emulator) : t('Emulator missing')}{c.own && ` · ${c.exts.join(', ')}`}</small>
            </span>
            <Button
             
              icon="settings"
              aria-label={t('Choose the emulator for {0}', c.name)}
              onClick={() => (c.emulator ? pickEmulator(c) : setWizard({ start: c.id }))}
            >
              {c.emulator ? t('Change') : t('Set up')}
            </Button>
            {c.emulator && (
              <Button icon="edit" onClick={() => setEditing({ id: c.id, args: c.args ?? '' })}>
                {t('Arguments')}
              </Button>
            )}
            <Button icon="folder"
             
              aria-label={t('Add a folder for {0}', c.name)}
              disabled={busy}
              onClick={() => pickFolder().then((path) => (path ? run(() => setConsoleFolder(c.id, path, true), true) : undefined), (e) => setMessage(String(e)))}
            >
              {t('Folder')}
            </Button>
            {c.own && (
              <Button
               
                icon="trash"
               
                variant={confirming === c.id ? 'confirm' : 'danger'}
               
                disabled={busy}
                onClick={() => (confirming === c.id ? run(() => deleteConsole(c.id)) : setConfirming(c.id))}
              >
                {confirming === c.id ? t('Confirm deletion') : t('Delete')}
              </Button>
            )}
            {c.custom && !c.own && (
              <Button icon="refresh" variant="subtle" onClick={() => run(() => setConsole(c.id, null, null))}>
                {t('Automatic')}
              </Button>
            )}
            {c.folders.map((f) => (
              <div key={f} className="field">
                <small className="path">{f}</small>
                <Button icon="close" variant="subtle" aria-label={t('Remove {0} from {1}', f, c.name)} disabled={busy} onClick={() => run(() => setConsoleFolder(c.id, f, false), true)}>{t('Remove folder')}</Button>
              </div>
            ))}
            {editing?.id === c.id && (
              <div className="field">
                <input
                  aria-label={t('Emulator arguments for {0}', c.name)}
                  value={editing.args}
                  onChange={(e) => setEditing({ id: c.id, args: e.target.value })}
                />
                <Button
                 
                  variant="primary"
                  onClick={() => {
                    run(() => setConsole(c.id, c.emulator, editing.args))
                    setEditing(null)
                  }}
                >
                  {t('Save')}
                </Button>
              </div>
            )}
          </li>
        ))}
      </ul>
    </>
  )
}
