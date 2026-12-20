import { useEffect, useRef } from 'react'
import { onWindows } from './api'
import { DialogHead } from './Back'
import { t } from './i18n'

/** What it does, on the keyboard, and on the Xbox and PlayStation controllers. */
const CONTROLS: [string, string[], string[]][] = [
  [t('Play'), ['Enter'], ['A', '✕']],
  [t('Game page'), ['I'], ['Y', '△']],
  [t('Options, such as closing the game'), [t('Right click')], ['X', '□']],
  [t('Back'), ['Esc'], ['B', '○']],
  [t('Search'), ['/'], ['View', 'Create']],
  [t('Change section'), ['PgUp', 'PgDn'], ['LB RB', 'L1 R1']],
  [t('Full screen'), ['F11'], ['Menu', 'Options']],
  [t('Random game'), ['R'], ['LS', 'L3']],
  [t('Go anywhere'), ['Ctrl + K'], []],
  [t('Favorite'), ['F'], []],
]

const Keys = ({ keys }: { keys: string[] }) => keys.map((k) => <kbd key={k}>{k}</kbd>)

/** The main controls on a single screen. */
export default function Guide({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  const open = <span><kbd>PS</kbd> {t('or')} <kbd>Windows + 1</kbd></span>
  return (
    <dialog ref={dialog} className="settings guide" onClose={onClose}>
      <DialogHead title={t('Quick guide')} onBack={() => dialog.current?.close()} />
      {onWindows && (
        <>
          <h3>{t('During a game')}</h3>
          <ol className="guide-steps">
            <li><b>{t('Game')}</b></li>
            <li>{open}<b>{t('Overlay')}</b><small>{t('Music, volume, screenshot and closing the game')}</small></li>
            <li>{open}<b>{t('Launcher')}</b><small>{t('In full screen, with the game still open')}</small></li>
          </ol>
          <p>{t('Esc goes from the overlay back to the game. The launcher must be open, even if only in the tray.')}</p>
        </>
      )}
      <h3>{t('In the launcher')}</h3>
      <table>
        <thead><tr><td /><th scope="col">{t('Keyboard')}</th><th scope="col">{t('Controller')}</th></tr></thead>
        <tbody>
          {CONTROLS.map(([what, keys, pad]) => (
            <tr key={what}><th scope="row">{what}</th><td><Keys keys={keys} /></td><td><Keys keys={pad} /></td></tr>
          ))}
        </tbody>
      </table>
    </dialog>
  )
}
