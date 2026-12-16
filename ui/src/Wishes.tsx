import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react'
import Button from './Button'
import { DialogHead } from './Back'
import { addWish, getWishes, importWishes, openWish, refreshWishes, removeWish, searchWishes, type Wish } from './api'
import { t } from './i18n'

/** Wishlist: Steam games to follow release and price. */
export default function Wishes({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [wishes, setWishes] = useState<Wish[]>()
  const [term, setTerm] = useState('')
  const [found, setFound] = useState<{ appid: number; name: string }[]>()
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const load = useCallback(
    () =>
      getWishes().then(
        // Upcoming ones first; then, the sales.
        (all) => setWishes(all.sort((a, b) => Number(b.coming_soon) - Number(a.coming_soon) || b.discount - a.discount || a.name.localeCompare(b.name))),
        (e) => setMessage(String(e)),
      ),
    [],
  )
  useEffect(() => {
    dialog.current?.showModal()
    dialog.current?.querySelector('input')?.focus()
    load()
  }, [load])
  const run = async (wait: string, action: () => Promise<string>) => {
    setBusy(true)
    setMessage(wait)
    try {
      setMessage(await action())
    } catch (e) {
      setMessage(String(e))
    }
    await load()
    setBusy(false)
  }
  const search = (e: FormEvent) => {
    e.preventDefault()
    if (!term.trim()) return
    run(t('Searching Steam…'), async () => {
      const list = await searchWishes(term)
      setFound(list)
      return list.length ? '' : t('No games found.')
    })
  }
  const known = new Set(wishes?.map((w) => w.appid))
  return (
    <dialog ref={dialog} className="settings wishes" onClose={onClose}>
      <DialogHead title={t('Wishlist')} onBack={() => dialog.current?.close()} />
      <form className="field" onSubmit={search}>
        <input aria-label={t('Game name')} placeholder={t('Game name')} value={term} onChange={(e) => setTerm(e.target.value)} />
        <Button icon="search" type="submit" busy={busy}>{t('Search')}</Button>
      </form>
      {found && found.length > 0 && (
        <ul className="rows">
          {found.map((f) => (
            <li key={f.appid}>
              <span>{f.name}</span>
              <Button disabled={busy || known.has(f.appid)} onClick={() => run(t('Checking the store…'), () => addWish(f.appid).then(() => t('{0} was added to the list.', f.name)))}>
                {known.has(f.appid) ? t('On the list') : t('Add')}
              </Button>
            </li>
          ))}
        </ul>
      )}
      <p role="status">{message}</p>
      <ul className="wish-list">
        {wishes?.map((w) => (
          <li key={w.appid}>
            {w.image ? <img src={w.image} alt="" loading="lazy" /> : <div className="no-art" />}
            <div>
              <b>{w.name}</b>
              <small>{w.coming_soon ? t('Coming: {0}', w.release || t('no date')) : w.release}</small>
              <small>
                {w.discount > 0 && <mark>-{w.discount}%</mark>} {w.price === 'Free' ? t('Free') : w.price}
              </small>
            </div>
            <div className="actions">
              <Button icon="external" aria-label={t('View {0} in the store', w.name)} onClick={() => openWish(w.appid).catch((e) => setMessage(String(e)))}>{t('View in store')}</Button>
              <Button variant="subtle" disabled={busy} aria-label={t('Remove {0} from the list', w.name)} onClick={() => run('', () => removeWish(w.appid).then(() => t('{0} was removed from the list.', w.name)))}>{t('Remove')}</Button>
            </div>
          </li>
        ))}
      </ul>
      {wishes?.length === 0 && <p>{t('The list is empty. Search for a game or bring in your Steam wishlist.')}</p>}
      <p className="muted">{t('Prices and dates from the Brazilian Steam store, checked once a day. The launcher tells you when a game comes out or goes on sale.')}</p>
      <div className="actions end">
        <Button icon="install"
         
          className="left"
          disabled={busy}
          title={t('Only works when the wishlist is public on your profile')}
          onClick={() => run(t('Reading your Steam wishlist. It may take a minute…'), () => importWishes().then(({ added, left }) => (left > 0 ? t('{0} games brought in. {1} left: repeat to continue.', added, left) : t('{0} games brought in.', added))))}
        >
          {t('Bring from Steam')}
        </Button>
        <Button icon="refresh" disabled={busy || !wishes?.length} onClick={() => run(t('Checking the store…'), () => refreshWishes(true).then(wishNews).then((text) => text || t('Nothing new.')))}>{t('Refresh')}</Button>
      </div>
    </dialog>
  )
}

/** The list's news in one sentence; empty if there is none. */
export const wishNews = (news: Awaited<ReturnType<typeof refreshWishes>>) =>
  news.map((n) => (n.news === 'released' ? t('{0} is out', n.name) : t('{0} is {1}% off', n.name, n.discount))).join(' · ')
