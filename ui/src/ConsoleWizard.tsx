import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import Back from './Back'
import { getEmulation, pickFile, pickFolder, saveConsole, scanEmulators, setConsole, setConsoleFolder, type ConsoleInfo } from './api'
import { t } from './i18n'

const OWN = 'own'
const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? ''

/** Console wizard: picks the console and, in two steps, the emulator and the games folder. */
export default function ConsoleWizard({ start, onClose, onDone }: { start?: string; onClose: () => void; onDone: (name: string) => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [consoles, setConsoles] = useState<ConsoleInfo[]>([])
  const [id, setId] = useState(start)
  const [step, setStep] = useState(start ? 1 : 0)
  const [own, setOwn] = useState({ name: '', exts: '', icon: null as string | null })
  const [emulator, setEmulator] = useState<string>()
  const [folder, setFolder] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const fail = (e: unknown) => setMessage(String(e))

  useEffect(() => {
    dialog.current?.showModal()
    getEmulation().then((e) => setConsoles(e.consoles), fail)
  }, [])

  const current = consoles.find((c) => c.id === id)
  const name = id === OWN ? own.name.trim() : (current?.name ?? '')
  const exe = emulator ?? current?.emulator ?? undefined
  const choose = (next: string) => {
    setId(next)
    setMessage('')
    if (next !== OWN) setStep(1)
  }

  const finish = async () => {
    setBusy(true)
    setMessage(t('Looking for games…'))
    try {
      const target = id === OWN ? await saveConsole({ id: null, ...own }) : id!
      // If something fails later, trying again does not create another console.
      if (id === OWN) setId(target)
      if (emulator) await setConsole(target, emulator, null)
      if (folder) await setConsoleFolder(target, folder, true)
      await scanEmulators()
      onDone(name)
      dialog.current?.close()
    } catch (e) {
      fail(e)
      setBusy(false)
    }
  }

  return (
    <dialog ref={dialog} className="settings" onClose={onClose}>
      <h2>{step === 0 ? t('Set up a console') : t('{0}: step {1} of 2', name, step)}</h2>
      {step === 0 && (
        <>
          <div className="chips">
            {consoles.map((c) => (
              <Button key={c.id} onClick={() => choose(c.id)}>
                {c.name}{c.emulator ? '' : t(' · Set up')}
              </Button>
            ))}
            <Button aria-pressed={id === OWN} onClick={() => choose(OWN)}>{t('Another console')}</Button>
          </div>
          {id === OWN && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                setStep(1)
              }}
            >
              <label htmlFor="c-name">{t('Console name')}</label>
              <input id="c-name" required value={own.name} onChange={(e) => setOwn({ ...own, name: e.target.value })} />
              <label htmlFor="c-exts">{t('Game file extensions')}</label>
              <input id="c-exts" required placeholder="zip, rom, bin" value={own.exts} onChange={(e) => setOwn({ ...own, exts: e.target.value })} />
              <label htmlFor="c-icon">{t('Icon (optional)')}</label>
              <div className="field">
                <input id="c-icon" readOnly value={own.icon ? fileName(own.icon) : ''} placeholder={t('JPG, PNG or WebP image')} />
                <Button icon="folder" onClick={() => pickFile('image').then((icon) => icon && setOwn((o) => ({ ...o, icon })), fail)}>{t('Browse')}</Button>
              </div>
              <div className="actions end"><Button type="submit" variant="primary">{t('Continue')}</Button></div>
            </form>
          )}
        </>
      )}
      {step === 1 && (
        <>
          <p>{t('Which program opens games for ')}{name}{t('? The launcher does not include emulators: choose one already on this PC.')}</p>
          <div className="field">
            <input readOnly aria-label={t('Emulator')} value={exe ?? ''} placeholder={t('No emulator chosen')} />
            <Button icon="folder" onClick={() => pickFile('program').then((path) => path && setEmulator(path), fail)}>{t('Browse')}</Button>
          </div>
          <div className="actions end">
            {!start && <Back onClick={() => setStep(0)} />}
            <Button variant="primary" disabled={!exe} onClick={() => setStep(2)}>{t('Continue')}</Button>
          </div>
        </>
      )}
      {step === 2 && (
        <>
          <p>{t('Which folder has the games for ')}{name}{t('? Nothing in it is changed.')}</p>
          <div className="field">
            <input readOnly aria-label={t('Games folder')} value={folder ?? current?.folders.join('; ') ?? ''} placeholder={t('No folder chosen')} />
            <Button icon="folder" onClick={() => pickFolder().then((path) => path && setFolder(path), fail)}>{t('Browse')}</Button>
          </div>
          {current && current.games > 0 && <p>{current.games === 1 ? t('1 game already found.') : t('{0} games already found.', current.games)}{t(' The folder is optional.')}</p>}
          <div className="actions end">
            <Back disabled={busy} onClick={() => setStep(1)} />
            <Button variant="primary" disabled={busy || (!folder && !current?.folders.length && !current?.games)} onClick={finish}>
              {t('Done')}
            </Button>
          </div>
        </>
      )}
      <p role="status">{message}</p>
      <div className="actions"><Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button></div>
    </dialog>
  )
}
