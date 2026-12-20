import { useEffect, useRef, useState, type ComponentProps } from 'react'
import Button from './Button'
import { DialogHead } from './Back'
import Appearance from './Appearance'
import EmulatorSettings from './EmulatorSettings'
import ExtensionSettings from './ExtensionSettings'
import ImageSettings from './ImageSettings'
import LibrarySettings from './LibrarySettings'
import type { Prefs } from './prefs'
import StoreSettings from './StoreSettings'
import SystemSettings from './SystemSettings'
import { t } from './i18n'

interface Props {
  prefs: Prefs
  onPrefs: (change: Partial<Prefs>) => void
  library: ComponentProps<typeof LibrarySettings>
  onClose: () => void
  onKeyChange: () => void
  /** Opens the first-time wizard again. */
  onSetup: () => void
  onGuide: () => void
  /** An extension was turned on or off. */
  onExtensions: () => void
}

const TABS = [t('Appearance'), t('Images'), t('Stores'), t('Emulators'), t('Library'), t('Extensions'), t('System')] as const

/** Settings: appearance, SteamGridDB key, emulators, collections and hidden items. */
export default function Settings({ prefs, onPrefs, library, onClose, onKeyChange, onSetup, onGuide, onExtensions }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [tab, setTab] = useState<(typeof TABS)[number]>(t('Appearance'))
  useEffect(() => {
    dialog.current?.showModal()
    dialog.current?.querySelector<HTMLElement>('.tabs .on')?.focus()
  }, [])

  return (
    <dialog ref={dialog} className="settings" onClose={(e) => e.target === e.currentTarget && onClose()}>
      <DialogHead title={t('Settings')} onBack={() => dialog.current?.close()} />
      <div className="tabs">
        {TABS.map((t) => (
          <button key={t} type="button" aria-pressed={tab === t} className={tab === t ? 'on' : ''} onClick={() => setTab(t)}>{t}</button>
        ))}
      </div>
      {tab === t('Appearance') && <Appearance prefs={prefs} onChange={onPrefs} />}
      {tab === t('Images') && <ImageSettings onChange={onKeyChange} />}
      {tab === t('Emulators') && <EmulatorSettings onChange={onKeyChange} />}
      {tab === t('Library') && <LibrarySettings {...library} />}
      {tab === t('Extensions') && <ExtensionSettings onChange={onExtensions} />}
      {tab === t('System') && <SystemSettings />}
      {tab === t('Stores') && <StoreSettings onChange={onKeyChange} />}
      <div className="actions end">
        <Button variant="subtle" className="left" onClick={() => {
          dialog.current?.close()
          onSetup()
        }}>{t('Setup assistant')}</Button>
        <Button variant="subtle" icon="info" onClick={() => {
          dialog.current?.close()
          onGuide()
        }}>{t('Quick guide')}</Button>
      </div>
    </dialog>
  )
}
