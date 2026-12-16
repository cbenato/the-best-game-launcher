import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import Back from './Back'
import { power, type PowerAction } from './api'
import { t } from './i18n'

const ACTIONS: [PowerAction, string, string][] = [
  ['sleep', t('Sleep'), t('The PC sleeps and resumes where you left off.')],
  ['restart', t('Restart'), t('Open programs will be closed.')],
  ['shutdown', t('Turn off'), t('Open programs will be closed.')],
]

/** Power in full-screen mode. Nothing happens without confirmation. */
export default function PowerMenu({ onClose, onError }: { onClose: () => void; onError: (e: unknown) => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [chosen, setChosen] = useState<(typeof ACTIONS)[number]>()
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  return (
    <dialog ref={dialog} className="settings power" onClose={onClose}>
      <h2>{chosen ? t('{0} the PC?', chosen[1]) : t('Power')}</h2>
      {chosen ? (
        <>
          <p>{chosen[2]}</p>
          <div className="actions" key="confirm">
            <Button autoFocus onClick={() => setChosen(undefined)}>{t('No, go back')}</Button>
            <Button
             
              variant="primary"
              onClick={() => {
                power(chosen[0]).catch(onError)
                dialog.current?.close()
              }}
            >
              {t('Yes, ')}{chosen[1].toLowerCase()}
            </Button>
          </div>
        </>
      ) : (
        <div className="actions">
          {ACTIONS.map((a) => <Button icon="power" key={a[0]} onClick={() => setChosen(a)}>{a[1]}</Button>)}
          <Back onClick={() => dialog.current?.close()} />
        </div>
      )}
    </dialog>
  )
}
