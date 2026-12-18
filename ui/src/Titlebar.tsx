import { useEffect, useState, type ReactNode } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { inTauri } from './api'
import Cover from './Cover'
import type { Item } from './data'
import { t } from './i18n'

interface Props {
  pinned: Item[]
  recent: Item[]
  onOpen: (item: Item) => void
  /** On the home screen, the sections and tools take the place of the quick games: one bar instead of two. */
  children?: ReactNode
}

/** Custom frame: pinned and recent games, drag area and window buttons. */
export default function Titlebar({ pinned, recent, onOpen, children }: Props) {
  const [max, setMax] = useState(false)
  useEffect(() => {
    if (!inTauri) return
    const read = () => void getCurrentWindow().isMaximized().then(setMax)
    read()
    const off = getCurrentWindow().onResized(read)
    return () => void off.then((f) => f())
  }, [])
  const quick = (i: Item) => (
    <button key={i.id} data-item={i.id} title={t('Open the page for {0}', i.name)} onClick={() => onOpen(i)}>
      <Cover item={i} />
      <b>{i.name}</b>
    </button>
  )
  return (
    <div className={children ? 'titlebar joined' : 'titlebar'} data-tauri-drag-region>
      <span className="brand"><img src="/favicon.svg" alt="" />The Best Game Launcher</span>
      {children ? (
        <header className="topbar joined-bar" data-nav>{children}</header>
      ) : (
        <div className="quick" data-nav aria-label={t('Pinned and recent')} role="group">
          {pinned.map(quick)}
          {pinned.length > 0 && recent.length > 0 && <hr />}
          {recent.map(quick)}
        </div>
      )}
      <div className="drag" data-tauri-drag-region />
      {inTauri && (
        <div className="window">
          <button tabIndex={-1} aria-label={t('Minimize')} onClick={() => getCurrentWindow().minimize()}>
            <svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg>
          </button>
          <button tabIndex={-1} aria-label={max ? t('Restore') : t('Maximize')} onClick={() => getCurrentWindow().toggleMaximize()}>
            <svg viewBox="0 0 10 10">{max ? <path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" /> : <path d="M.5.5h9v9h-9z" />}</svg>
          </button>
          <button tabIndex={-1} aria-label={t('Close')} onClick={() => getCurrentWindow().close()}>
            <svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg>
          </button>
        </div>
      )}
    </div>
  )
}
