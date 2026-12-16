import { useCallback, useEffect, useState } from 'react'
import Button from './Button'
import { getUpdate, openUpdateFolder, pickUpdateFolder, type Update } from './api'
import { t } from './i18n'

/** Version in use and notice of a newer installer in a folder on the PC. */
export default function UpdateSettings() {
  const [update, setUpdate] = useState<Update>()
  const [message, setMessage] = useState('')
  const fail = (e: unknown) => setMessage(String(e))
  const load = useCallback(() => getUpdate().then(setUpdate, (e) => setMessage(String(e))), [])
  useEffect(() => {
    load()
  }, [load])
  if (!update) return <p role="status">{message}</p>
  return (
    <>
      <h3>{t('Version')}</h3>
      <p>
        {t('Version {0}', update.current)}{update.portable && ` · ${t('portable, with the data next to the program')}`}
        {update.found && <><br /><b>{t('Version {0} is in the installers folder.', update.found)}</b></>}
        {update.folder && !update.found && <><br />{t('No newer installer in the folder.')}</>}
      </p>
      <p>{t('Choose the folder where you keep the installers to be told when there is a newer one. The launcher does not go online for this.')}{update.folder && <small> {update.folder}</small>}</p>
      <div className="actions">
        <Button icon="folder" onClick={() => pickUpdateFolder().then(load, fail)}>{update.folder ? t('Change folder') : t('Choose folder')}</Button>
        {update.folder && <Button variant={update.found ? 'primary' : 'secondary'} onClick={() => openUpdateFolder().catch(fail)}>{t('Open folder#update')}</Button>}
      </div>
      <p role="status">{message}</p>
    </>
  )
}
