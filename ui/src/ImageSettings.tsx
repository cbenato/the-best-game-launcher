import { hasIgdbKeys, hasSgdbKey, setIgdbKeys, setSgdbKey } from './api'
import { t } from './i18n'
import KeyForm from './KeyForm'

/** Optional keys of the image and info sources. */
export default function ImageSettings({ onChange }: { onChange: () => void }) {
  return (
    <>
      <KeyForm
        id="sgdb"
        label={t('SteamGridDB API key')}
        help={t('Used only to get covers, backgrounds and logos missing from this PC. Create yours for free at steamgriddb.com, in your profile preferences, under API. It is kept in the key vault of your system.')}
        has={hasSgdbKey}
        save={setSgdbKey}
        onChange={onChange}
      />
      <KeyForm
        id="igdb"
        user={t('Client ID')}
        label={t('IGDB, through Twitch')}
        help={t('Optional. Adds descriptions, genres, screenshots and covers for games the other sources do not know, including shortcuts and consoles. Create a free application at dev.twitch.tv/console, of the Confidential type, and paste the Client ID and Client Secret here. They are kept in the key vault of your system.')}
        has={hasIgdbKeys}
        save={setIgdbKeys}
        onChange={onChange}
      />
    </>
  )
}
