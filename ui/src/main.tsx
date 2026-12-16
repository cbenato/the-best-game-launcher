import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { getSystem, isFullscreen, loadPrefs } from './api'
import { applyLook, readPrefs } from './prefs'
import { setLanguage } from './i18n'
import './index.css'
import './buttons.css'
import App from './App.tsx'

// In a new window, like a portable copy's, the chosen language is only in the database.
if (!window.localStorage.getItem('language')) {
  const { language } = await getSystem().catch(() => ({ language: null }))
  if (language) setLanguage(language)
}

// The appearance comes before the first screen, so the theme does not flash. Without it, the default applies.
const saved = readPrefs(await loadPrefs().catch(() => null))
applyLook(saved.look)
const fullscreen = await isFullscreen().catch(() => false)
document.documentElement.classList.toggle('tv', fullscreen)

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App saved={saved} fullscreen={fullscreen} />
  </StrictMode>,
)
