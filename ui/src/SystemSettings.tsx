import Button, { Choices } from './Button'
import UpdateSettings from './UpdateSettings'
import { useEffect, useState } from 'react'
import { exportBackup, getSystem, importBackup, onWindows, setSystem, type System } from './api'
import { musicConnect, musicDisconnect, onMusicConnected } from './overlayApi'
import { language, setLanguage, t, type Language } from './i18n'

const ON_LAUNCH: [System['on_launch'], string][] = [
  ['keep', t('Keep the window')],
  ['minimize', t('Minimize')],
  ['tray', t('Go to the tray')],
]
const LANGUAGES: [Language, string][] = [['en', 'English'], ['pt-BR', 'Português']]
const MODIFIERS = ['Control', 'Alt', 'Shift', 'Meta']

/** Pressed keys, in the core's format, or `undefined` while the combination is incomplete. */
function combination(e: React.KeyboardEvent): string | undefined {
  if (MODIFIERS.includes(e.key)) return undefined
  const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter(Boolean)
  return parts.length > 0 ? [...parts, e.code.replace(/^(Key|Digit)/, '')].join('+') : undefined
}

/** Screen language. Changing it reloads the window. */
export function LanguageChoice({ onChoose }: { onChoose?: () => void }) {
  const [message, setMessage] = useState('')
  const choose = async (value: Language) => {
    try {
      await setSystem({ ...(await getSystem()), language: value })
      onChoose?.()
      setLanguage(value)
    } catch (e) {
      setMessage(String(e))
    }
  }
  return (
    <>
      <Choices lang label={t('Language')} options={LANGUAGES} value={language} onChoose={(value) => value !== language && choose(value)} />
      {message && <p role="status">{message}</p>}
    </>
  )
}

/** Tray, global shortcut, start with Windows, what to do when playing, and backup. */
export default function SystemSettings() {
  const [system, setValues] = useState<System>()
  const [recording, setRecording] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [message, setMessage] = useState('')
  const [connecting, setConnecting] = useState(false)
  const fail = (e: unknown) => setMessage(String(e))
  const connected = () => setMessage(t('YouTube Music is connected. Your playlists are in the overlay.'))
  useEffect(() => onMusicConnected(connected), [])
  useEffect(() => {
    getSystem().then(setValues, (e) => setMessage(String(e)))
  }, [])
  if (!system) return <p role="status">{message}</p>

  const save = async (change: Partial<System>) => {
    setMessage('')
    const next = { ...system, ...change }
    try {
      await setSystem(next)
      setValues(next)
    } catch (e) {
      fail(e)
    }
  }
  const check = (key: 'tray' | 'autostart' | 'home_button' | 'home_key' | 'overlay' | 'auto_saves', label: string) => (
    <label className="check">
      <input type="checkbox" checked={system[key]} onChange={(e) => save({ [key]: e.target.checked })} />
      {label}
    </label>
  )
  const restore = async () => {
    if (!confirming) return setConfirming(true)
    setConfirming(false)
    try {
      // The library is a different one: the screen starts over.
      if (await importBackup()) {
        const { language } = await getSystem()
        setLanguage(language ?? 'en')
        window.location.reload()
      }
    } catch (e) {
      fail(e)
    }
  }

  return (
    <>
      <LanguageChoice />
      <h3>{t('Window')}</h3>
      <label className="check">
        <input type="checkbox" checked={!system.windowed} onChange={(e) => save({ windowed: !e.target.checked })} />
        {t('Start in full screen')}
      </label>
      {check('tray', t('When closed, stay in the system tray'))}
      {check('autostart', t('Start with the system, in the tray'))}
      <Choices label={t('When a game opens')} options={ON_LAUNCH} value={system.on_launch} onChoose={(on_launch) => save({ on_launch })} />
      <div className="option" role="group" aria-label={t('Shortcut to show the launcher')}>
        <span>{t('Shortcut to show the launcher from anywhere')}</span>
        <div className="field">
          <Button
           
            aria-pressed={recording}
            onClick={() => setRecording(!recording)}
            onBlur={() => setRecording(false)}
            onKeyDown={(e) => {
              if (!recording || e.key === 'Tab') return
              e.preventDefault()
              e.stopPropagation()
              if (e.key === 'Escape') return setRecording(false)
              const keys = combination(e)
              if (!keys) return
              setRecording(false)
              save({ hotkey: keys })
            }}
          >
            {recording ? t('Press the keys, with Ctrl, Alt or Shift') : (system.hotkey ?? t('Choose keys'))}
          </Button>
          {system.hotkey && !recording && <Button variant="subtle" onClick={() => save({ hotkey: null })}>{t('Turn off')}</Button>}
        </div>
      </div>
      {onWindows && (
        <>
          <h3>{t('Home button on the controller')}</h3>
          {check('home_button', t('The PS button brings up the launcher, ahead of Steam and others'))}
          {check('home_key', t('Windows + 1 on the keyboard does the same'))}
          {(system.home_button || system.home_key) && check('overlay', t('With a game open, show the options over it first'))}
          <p>{t('Connect your YouTube Music account to choose recent playlists without leaving the game. The sign-in stays in a window of its own on this PC.')}</p>
          <div className="actions">
            <Button icon="link" busy={connecting} onClick={() => {
              setConnecting(true)
              musicConnect().then((now) => now.connected && connected(), fail).finally(() => setConnecting(false))
            }}>{t('Connect YouTube Music')}</Button>
            <Button variant="subtle" onClick={() => musicDisconnect().then(() => setMessage(t('YouTube Music was disconnected.')), fail)}>{t('Disconnect')}</Button>
          </div>
        </>
      )}
      <h3>{t('Saves')}</h3>
      {check('auto_saves', t('If Ludusavi is installed, back up saves when a game closes'))}
      <UpdateSettings />
      <h3>{t('Library backup')}</h3>
      <p>{t('Keeps shortcuts, edits, collections, time, journal, appearance and your covers. Games and the SteamGridDB key are left out.')}</p>
      <div className="actions">
        <Button icon="save" onClick={() => exportBackup().then((path) => path && setMessage(t('Backup saved to {0}', path)), fail)}>{t('Save backup')}</Button>
        <Button variant={confirming ? 'confirm' : 'secondary'} icon="undo" onClick={restore} onBlur={() => setConfirming(false)}>
          {confirming ? t('Confirm: replace the current library') : t('Restore backup')}
        </Button>
      </div>
      {confirming && <p>{t('The current library is not lost: it goes to the “before-restore” folder, next to the launcher’s data.')}</p>}
      <p role="status">{message}</p>
    </>
  )
}
