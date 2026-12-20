import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { closeGame, getManual, onWindows, openFolder, openManual, openStore, resumeGame, setInCollection, type Collection } from './api'
import { playLabel, type ItemActions } from './Card'
import { canInstall, STATUS_LABEL, type Item, type Status } from './data'
import Icon, { type IconName } from './Icon'
import { t } from './i18n'

/** Where the menu starts: at the pointer, or over the item when it came from the keyboard or controller. */
export interface MenuAt {
  id: string
  x: number
  y: number
}

const EDGE = 8
/** Text fields keep the Windows menu, for copying and pasting. */
const TEXT = 'input:not([type=checkbox], [type=color], [type=range]), textarea'

/** The item under a screen element. */
export function itemAt(el: Element | null): MenuAt | undefined {
  const root = el?.closest<HTMLElement>('[data-card], [data-item]')
  const id = root?.dataset.card ?? root?.dataset.item
  if (!root || !id) return undefined
  const r = (root.querySelector(':scope > .cover') ?? root).getBoundingClientRect()
  return { id, x: r.left + Math.min(r.width / 2, 160), y: r.top + Math.min(r.height / 3, 160) }
}

/** Replaces the browser menu with the game's, across the whole app. */
export function listenContextMenu(open: (at: MenuAt) => void): () => void {
  const listen = (e: MouseEvent) => {
    const el = e.target as Element
    if (el.closest(TEXT)) return
    e.preventDefault()
    const at = itemAt(el)
    if (!at) return
    // The Menu key and Shift+F10 arrive without a pointer.
    const mouse = (e as PointerEvent).pointerType !== ''
    const card = el.closest<HTMLElement>('[data-card]')
    if (mouse) card?.focus({ preventScroll: true })
    open(mouse ? { ...at, x: e.clientX, y: e.clientY } : at)
  }
  window.addEventListener('contextmenu', listen)
  return () => window.removeEventListener('contextmenu', listen)
}

type Page = 'main' | 'status' | 'collections' | 'remove'

/** A game's options. It is a modal dialog: arrows, controller, Esc and B already work in it. */
export default function ItemMenu({ at, item, actions, pins, collections, onCollections, onDelete, onClose, onError }: {
  at: MenuAt
  item: Item
  actions: ItemActions
  pins: string[]
  collections: Collection[]
  onCollections: () => void
  /** Deletes a manual shortcut. */
  onDelete: (item: Item) => void
  onClose: () => void
  onError: (e: unknown) => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [page, setPage] = useState<Page>('main')
  const [manual, setManual] = useState(false)
  useEffect(() => {
    let current = true
    getManual(item.id).then((path) => current && setManual(path !== null), () => undefined)
    return () => {
      current = false
    }
  }, [item.id])
  useLayoutEffect(() => {
    const menu = dialog.current
    if (!menu) return
    if (!menu.open) menu.showModal()
    // Near the edge, the menu moves back to fit entirely.
    const { offsetWidth: w, offsetHeight: h } = menu
    menu.style.left = `${Math.max(EDGE, Math.min(at.x, window.innerWidth - w - EDGE))}px`
    menu.style.top = `${Math.max(EDGE, Math.min(at.y, window.innerHeight - h - EDGE))}px`
    menu.querySelector<HTMLElement>('button:not(:disabled)')?.focus()
  }, [at, page])
  useEffect(() => {
    const close = () => dialog.current?.close()
    window.addEventListener('resize', close)
    return () => window.removeEventListener('resize', close)
  }, [])

  /** Closes first: the action may open another dialog. */
  const entry = (label: ReactNode, run: () => void, extra: { disabled?: boolean; danger?: boolean; icon?: IconName } = {}) => (
    <button type="button" disabled={extra.disabled} className={extra.danger ? 'danger' : undefined} onClick={() => {
      dialog.current?.close()
      run()
    }}>{extra.icon && <Icon name={extra.icon} />}{label}</button>
  )
  const go = (label: string, to: Page, icon?: IconName) => <button type="button" onClick={() => setPage(to)}>{icon && <Icon name={icon} />}{label}<i aria-hidden="true">›</i></button>
  const back = <button type="button" onClick={() => setPage('main')}><Icon name="back" />{t('Back')}</button>
  const pinned = pins.includes(item.id)

  return (
    <dialog
      ref={dialog}
      className="item-menu"
      aria-label={t('Options for {0}', item.name)}
      onClose={onClose}
      onPointerDown={(e) => {
        // Only the backdrop: inside the menu, the target is always a child.
        const r = e.currentTarget.getBoundingClientRect()
        if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) e.currentTarget.close()
      }}
    >
      <b>{page === 'remove' ? t('Remove {0}?', item.name) : item.name}</b>
      {page === 'main' && (
        <div key="main">
          {canInstall(item) ? entry(t('Install'), () => actions.install(item), { icon: 'install' }) : !item.running && entry(playLabel(item), () => actions.play(item), { disabled: item.missing || item.starting, icon: 'play' })}
          {item.running && onWindows && entry(t('Back to the game'), () => resumeGame([item, ...(item.copies ?? [])].map((i) => i.id)).catch(onError), { icon: 'play' })}
          {item.running && entry(t('Close game'), () => closeGame(item).catch(onError), { danger: true, icon: 'close' })}
          {entry(t('View details'), () => actions.open(item), { icon: 'info' })}
          <hr />
          {entry(item.favorite ? t('Remove from favorites') : t('Favorite'), () => actions.favorite(item, !item.favorite), { icon: 'favorite' })}
          {entry(pinned ? t('Unpin from the top') : t('Pin to the top'), () => actions.pin(item), { icon: 'pin' })}
          {go(t('Status'), 'status', 'tag')}
          {go(t('Collections'), 'collections', 'copies')}
          <hr />
          {entry(t('Choose cover'), () => actions.cover(item), { icon: 'image' })}
          {entry(t('Edit name and cover'), () => actions.edit(item), { icon: 'edit' })}
          {entry(t('Badge and custom fields'), () => actions.mark(item), { icon: 'bookmark' })}
          {item.kind !== 'site' && !item.missing && entry(t('Open folder'), () => openFolder(item.id).catch(onError), { icon: 'folder' })}
          {manual && entry(t('Open manual'), () => openManual(item.id).catch(onError), { icon: 'external' })}
          {item.source === 'steam' && entry(t('View on the Steam store'), () => openStore(item.id).catch(onError), { icon: 'external' })}
          <hr />
          {entry(item.hidden ? t('Unhide') : t('Hide'), () => actions.hide(item), { icon: item.hidden ? 'eye' : 'hide' })}
          {item.source === 'manual' && go(t('Remove shortcut'), 'remove', 'trash')}
          {item.missing && !item.owned && entry(t('Remove from library'), () => actions.remove(item), { danger: true, icon: 'trash' })}
        </div>
      )}
      {page === 'status' && (
        <div key="status">
          {back}
          <hr />
          {(Object.keys(STATUS_LABEL) as Status[]).map((s) => (
            <span key={s}>{entry(<>{STATUS_LABEL[s]}{item.status === s && <i>✓</i>}</>, () => actions.status(item, s, s === 'beaten' ? (item.finished ?? Math.floor(Date.now() / 1000)) : undefined))}</span>
          ))}
          {item.status && entry(t('No status'), () => actions.status(item, null))}
        </div>
      )}
      {page === 'collections' && (
        <div key="collections">
          {back}
          <hr />
          {collections.map((c) => {
            const on = c.items.includes(item.id)
            return <span key={c.id}>{entry(<>{c.name}{on && <i>✓</i>}</>, () => setInCollection(c.id, item.id, !on).then(onCollections, onError))}</span>
          })}
          {entry(t('Create on the game page'), () => actions.open(item))}
        </div>
      )}
      {page === 'remove' && (
        <div key="remove">
          <p>{t('The shortcut leaves the launcher. The program stays on this PC.')}</p>
          <button type="button" onClick={() => setPage('main')}>{t('No, go back')}</button>
          {entry(t('Yes, remove'), () => onDelete(item), { danger: true, icon: 'trash' })}
        </div>
      )}
    </dialog>
  )
}
