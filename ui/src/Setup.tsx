import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import Back from './Back'
import Appearance from './Appearance'
import EmulatorSettings from './EmulatorSettings'
import { t } from './i18n'
import ImageSettings from './ImageSettings'
import type { Prefs } from './prefs'
import StoreSettings from './StoreSettings'
import { LanguageChoice } from './SystemSettings'

/** Changing the language reloads the screen: the wizard resumes where it was. */
const RESUME = 'setup'
export const resumingSetup = () => sessionStorage.getItem(RESUME) !== null

const STEPS = [t('Welcome'), t('Stores'), t('Consoles'), t('Images and game info'), t('Appearance')]

/** First setup. Everything is optional and also available in Settings. */
export default function Setup({ prefs, onPrefs, onChange, onFind, onClose }: {
  prefs: Prefs
  onPrefs: (change: Partial<Prefs>) => void
  /** Something changed in the library. */
  onChange: () => void
  /** Opens the search for games outside the stores. */
  onFind: () => void
  onClose: () => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [step, setStep] = useState(0)
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  useEffect(() => {
    dialog.current?.scrollTo(0, 0)
    dialog.current?.querySelector<HTMLElement>('[data-next]')?.focus({ preventScroll: true })
  }, [step])
  const last = step === STEPS.length - 1
  const finish = () => dialog.current?.close()
  return (
    <dialog
      ref={dialog}
      className="settings setup"
      onClose={(e) => {
        // The console wizard closes on top of this one.
        if (e.target !== e.currentTarget) return
        sessionStorage.removeItem(RESUME)
        onClose()
      }}
    >
      <p className="muted">{t('Step {0} of {1}', step + 1, STEPS.length)}</p>
      <h2>{STEPS[step]}</h2>
      {step === 0 && (
        <>
          <p>{t('All the games on this PC in one place. A few steps and the launcher is set up your way. Nothing here is required, and you can change it all later in Settings.')}</p>
          <LanguageChoice onChoose={() => sessionStorage.setItem(RESUME, '1')} />
        </>
      )}
      {step === 1 && (
        <>
          <StoreSettings onChange={onChange} />
          <p>{t('Any games installed outside the stores?')}</p>
          <div className="actions"><Button icon="find" onClick={onFind}>{t('Find games on this PC')}</Button></div>
        </>
      )}
      {step === 2 && <EmulatorSettings onChange={onChange} />}
      {step === 3 && <ImageSettings onChange={onChange} />}
      {step === 4 && <Appearance prefs={prefs} onChange={onPrefs} />}
      <div className="actions end sticky">
        <Button variant="subtle" className="left" onClick={finish}>{last ? t('Close') : t('Skip the rest')}</Button>
        {step > 0 && <Back onClick={() => setStep(step - 1)} />}
        <Button data-next variant="primary" onClick={() => (last ? finish() : setStep(step + 1))}>{last ? t('Start playing') : t('Continue')}</Button>
      </div>
    </dialog>
  )
}
