import { useCallback, useEffect, useState } from 'react'
import Button from './Button'
import { createExample, getThemes, installTheme, openPackFolder, type Theme } from './api'
import { t } from './i18n'
import { themeLook, type Prefs } from './prefs'

/** Themes in folders: appearance options and a style sheet. */
export default function ThemePicker({ prefs, onChange }: { prefs: Prefs; onChange: (change: Partial<Prefs>) => void }) {
  const { look } = prefs
  const [themes, setThemes] = useState<Theme[]>([])
  const [message, setMessage] = useState('')
  const fail = (e: unknown) => setMessage(String(e))
  const load = useCallback(() => getThemes().then(setThemes, (e) => setMessage(String(e))), [])
  useEffect(() => {
    load()
    // Whoever edits the folder comes back here and already sees the result.
    window.addEventListener('focus', load)
    return () => window.removeEventListener('focus', load)
  }, [load])
  const use = (theme: Theme) => {
    // Choosing it again rereads the file: useful when creating a theme.
    if (look.pack === theme.id) window.dispatchEvent(new Event('theme-changed'))
    const before = look.pack && prefs.beforeTheme ? prefs.beforeTheme : look
    onChange({ beforeTheme: before, look: { ...before, ...themeLook(theme.look), pack: theme.id } })
  }
  const current = themes.find((x) => x.id === look.pack)
  return (
    <>
      <h3>{t('Installed themes')}</h3>
      <p>{t('A theme is a folder, or a .zip, with colors and styles for the whole launcher. Only install themes from people you trust.')}</p>
      <ul className="rows">
        {themes.map((theme) => (
          <li key={theme.id}>
            <span>{theme.name}{theme.author && <small>{t('By {0}', theme.author)}</small>}</span>
            <Button aria-pressed={look.pack === theme.id} icon={look.pack === theme.id ? 'check' : undefined} onClick={() => use(theme)}>{look.pack === theme.id ? t('In use') : t('Use')}</Button>
          </li>
        ))}
      </ul>
      {look.pack && !current && <p>{t('The theme in use is no longer in the folder.')}</p>}
      {current && look.contrast && <p>{t('With high contrast on, theme styles are left out.')}</p>}
      <div className="actions">
        {look.pack && <Button variant="subtle" onClick={() => onChange({ look: { ...(prefs.beforeTheme ?? look), pack: null } })}>{t('Turn off the theme')}</Button>}
        <Button icon="install" onClick={() => installTheme().then(load, fail)}>{t('Install from a .zip')}</Button>
        <Button icon="add" onClick={() => createExample('themes').then(load, fail)}>{t('Create an example')}</Button>
        <Button icon="folder" onClick={() => openPackFolder('themes').catch(fail)}>{t('Open the themes folder')}</Button>
      </div>
      <p role="status">{message}</p>
    </>
  )
}
