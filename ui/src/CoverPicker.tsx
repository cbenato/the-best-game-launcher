import { useCallback, useEffect, useRef, useState } from 'react'
import Button from './Button'
import { chooseCover, composeCover, coverOptions, type CoverOption } from './api'
import type { Item } from './data'
import { t } from './i18n'

/** Several SteamGridDB covers to choose one from. */
export default function CoverPicker({ item, onClose, onChange }: { item: Item; onClose: () => void; onChange: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [covers, setCovers] = useState<CoverOption[]>()
  const [term, setTerm] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const look = useCallback(
    (other?: string) => {
      setCovers(undefined)
      setMessage('')
      coverOptions(item.id, other).then(setCovers, (e) => {
        setCovers([])
        setMessage(String(e))
      })
    },
    [item.id],
  )
  useEffect(() => {
    dialog.current?.showModal()
    look()
  }, [look])
  const choose = async (make: () => Promise<void>) => {
    setBusy(true)
    try {
      await make()
      onChange()
      dialog.current?.close()
    } catch (e) {
      setMessage(String(e))
      setBusy(false)
    }
  }
  return (
    <dialog ref={dialog} className="settings covers" onClose={onClose}>
      <h2>{t('Choose cover: {0}', item.name)}</h2>
      <form
        className="field"
        onSubmit={(e) => {
          e.preventDefault()
          look(term.trim() || undefined)
        }}
      >
        <input aria-label={t('Search by another name')} placeholder={t('Search by another name')} value={term} onChange={(e) => setTerm(e.target.value)} />
        <Button icon="search" type="submit">{t('Search')}</Button>
      </form>
      <p role="status">{message || (!covers ? t('Looking for covers…') : covers.length === 0 ? t('No covers found.') : t('Images from SteamGridDB, made by the community.'))}</p>
      <div className="cover-options">
        {covers?.map((c) => (
          <button key={c.url} type="button" disabled={busy} title={c.author && t('By {0}', c.author)} aria-label={t('Use this cover')} onClick={() => choose(() => chooseCover(item.id, c.url))}>
            <img src={c.thumb} alt="" loading="lazy" />
          </button>
        ))}
      </div>
      <div className="actions end">
        <Button icon="image" className="left" disabled={busy} title={t("Uses the art and logo from the game's page")} onClick={() => choose(() => composeCover(item.id))}>{t('Build from art and logo')}</Button>
        <Button variant="subtle" onClick={() => dialog.current?.close()}>{t('Cancel')}</Button>
      </div>
    </dialog>
  )
}
