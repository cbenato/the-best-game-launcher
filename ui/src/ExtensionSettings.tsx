import { useCallback, useEffect, useState } from 'react'
import Button from './Button'
import { createExample, getExtensions, openPackFolder, setExtension, type Extension } from './api'
import { t } from './i18n'

const WHEN: Record<Extension['event'], string> = {
  'app-start': t('When the launcher opens'),
  'game-start': t('When a game opens'),
  'game-exit': t('When a game closes'),
  command: t('From Ctrl+K'),
}

/** Local programs that run at certain moments. Nothing comes turned on. */
export default function ExtensionSettings({ onChange }: { onChange: () => void }) {
  const [list, setList] = useState<Extension[]>()
  const [confirming, setConfirming] = useState('')
  const [message, setMessage] = useState('')
  const fail = (e: unknown) => setMessage(String(e))
  const load = useCallback(() => getExtensions().then(setList, (e) => setMessage(String(e))), [])
  useEffect(() => {
    load()
    window.addEventListener('focus', load)
    return () => window.removeEventListener('focus', load)
  }, [load])
  const toggle = (e: Extension) => {
    if (!e.enabled && confirming !== e.id) return setConfirming(e.id)
    setConfirming('')
    setMessage('')
    setExtension(e.id, !e.enabled).then(load).then(onChange, fail)
  }
  return (
    <>
      <p>{t('An extension is a folder with an extension.json file and an .exe, .bat or .cmd program, which runs with the same permissions as you. Only turn on what you know. If the program changes, it turns itself off.')}</p>
      <ul className="rows">
        {list?.map((e) => (
          <li key={e.id}>
            <span>{e.name}<small>{WHEN[e.event]}{e.description && ` · ${e.description}`}</small><small>{e.program}</small></span>
            <Button aria-pressed={e.enabled} icon={e.enabled ? 'check' : undefined} onBlur={() => setConfirming('')} onClick={() => toggle(e)}>
              {e.enabled ? t('On') : confirming === e.id ? t('Confirm: let it run') : t('Turn on')}
            </Button>
          </li>
        ))}
      </ul>
      {list?.length === 0 && <p>{t('No extensions in the folder.')}</p>}
      <div className="actions">
        <Button icon="add" onClick={() => createExample('extensions').then(load, fail)}>{t('Create an example')}</Button>
        <Button icon="folder" onClick={() => openPackFolder('extensions').catch(fail)}>{t('Open the extensions folder')}</Button>
      </div>
      <p role="status">{message}</p>
    </>
  )
}
