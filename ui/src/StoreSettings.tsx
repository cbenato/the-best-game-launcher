import { useCallback, useEffect, useState } from 'react'
import Button from './Button'
import { getGameFolders, getStores, hasSteamKey, setSteamKey, openLogFolder, pickFolder, setGameFolder, setStore, type Store } from './api'
import KeyForm from './KeyForm'
import { SOURCE_LABEL } from './data'
import { t, translateCore } from './i18n'

/** Enabled stores and extra game folders. */
export default function StoreSettings({ onChange }: { onChange: () => void }) {
  const [stores, setStores] = useState<Store[]>()
  const [folders, setFolders] = useState<string[]>([])
  const [message, setMessage] = useState('')
  const fail = useCallback((e: unknown) => setMessage(String(e)), [])
  const load = useCallback(() => {
    getStores().then(setStores, fail)
    getGameFolders().then(setFolders, fail)
  }, [fail])
  useEffect(() => {
    load()
  }, [load])
  const run = async (action: Promise<unknown>, library: boolean) => {
    setMessage('')
    try {
      await action
      load()
      if (library) onChange()
    } catch (e) {
      fail(e)
    }
  }
  return (
    <>
      <h3>{t('Stores')}</h3>
      <p>{t('A store you turn off leaves the library. Time played and edits are kept.')}</p>
      {!stores && <p>{t('Checking the stores…')}</p>}
      <ul className="rows">
        {stores?.map((s) => (
          <li key={s.source}>
            <label>
              <input type="checkbox" checked={s.enabled} onChange={(e) => run(setStore(s.source, e.target.checked), true)} />
              <span>
                {SOURCE_LABEL[s.source]}
                <small>{'Err' in s.games ? translateCore(s.games.Err) : s.games.Ok === 1 ? t('1 game installed') : t('{0} games installed', s.games.Ok)}</small>
              </span>
            </label>
          </li>
        ))}
      </ul>
      <h3>{t('Steam account games')}</h3>
      <p>{t('The ones not on this PC show up in the “Not installed” filter. Without a key, only games you have opened or synced here are listed.')}</p>
      <KeyForm
        id="steam-key"
        label={t('Steam Web API key')}
        help={t('Optional, for the full list. Create yours for free at steamcommunity.com/dev/apikey. It is kept in the key vault of your system.')}
        has={hasSteamKey}
        save={setSteamKey}
        onChange={onChange}
      />
      <h3>{t('Extra folders')}</h3>
      <p>{t('More places for “Find games”. Each subfolder is one game. Nothing in them is changed.')}</p>
      <ul className="rows">
        {folders.map((f) => (
          <li key={f}>
            <span>{f}</span>
            <Button icon="close" variant="subtle" aria-label={t('Remove the folder {0}', f)} onClick={() => run(setGameFolder(f, false), false)}>{t('Remove')}</Button>
          </li>
        ))}
      </ul>
      <div className="actions">
        <Button icon="folder" onClick={() => pickFolder().then((path) => (path ? run(setGameFolder(path, true), false) : undefined), fail)}>{t('Add folder')}</Button>
        <Button icon="refresh" onClick={onChange}>{t('Refresh library')}</Button>
        <Button icon="external" variant="subtle" onClick={() => openLogFolder().catch(fail)}>{t('Open the error log')}</Button>
      </div>
      <p role="status">{message}</p>
    </>
  )
}
