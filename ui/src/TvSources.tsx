import { useEffect, useRef, useState } from 'react'
import Button, { Choices } from './Button'
import { DialogHead } from './Back'
import { getSource, readMessage, removeSource, saveSource, type SourceForm, type TvSource } from './tvApi'
import type { TvPrefs } from './prefs'
import { locale, t } from './i18n'

const EMPTY: SourceForm = { id: null, name: '', kind: 'xtream', connections: 1, url: '', server: '', user: '', pass: '', guide: '' }

const when = (at: number) => new Date(at * 1000).toLocaleString(locale, { dateStyle: 'short', timeStyle: 'short' })

/** The person's IPTV lists and how TV plays. */
export default function TvSources({ sources, prefs, refreshing, onPrefs, onSaved, onRefresh, onClose, onError }: {
  sources: TvSource[]
  prefs: TvPrefs
  refreshing: boolean
  onPrefs: (change: Partial<TvPrefs>) => void
  onSaved: (id: number) => void
  onRefresh: (id: number | null) => void
  onClose: () => void
  onError: (e: unknown) => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [form, setForm] = useState<SourceForm>()
  const [hasPassword, setHasPassword] = useState(false)
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [removing, setRemoving] = useState<number>()
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  // Opens straight on the form when there is no list yet.
  useEffect(() => {
    if (sources.length === 0) setForm((f) => f ?? EMPTY)
  }, [sources.length])

  const change = (c: Partial<SourceForm>) => setForm((f) => f && { ...f, ...c })
  const edit = async (id: number) => {
    try {
      const s = await getSource(id)
      setForm({ ...EMPTY, ...s, id, pass: '' })
      setHasPassword(s.has_password)
      setStatus('')
    } catch (e) {
      onError(e)
    }
  }
  const paste = async (text: string) => {
    setMessage(text)
    const found = await readMessage(text).catch(() => null)
    if (found) {
      change({ ...found, kind: 'xtream' })
      setStatus(t('Server, user and password filled in from the message.'))
    }
  }
  const submit = async () => {
    if (!form) return
    setBusy(true)
    try {
      const id = await saveSource(form)
      setForm(undefined)
      setMessage('')
      onSaved(id)
    } catch (e) {
      setStatus(String(e))
    } finally {
      setBusy(false)
    }
  }
  const remove = async (id: number) => {
    if (removing !== id) return setRemoving(id)
    try {
      await removeSource(id)
      setRemoving(undefined)
      onSaved(id)
    } catch (e) {
      onError(e)
    }
  }

  return (
    <dialog ref={dialog} className="settings tv-sources" onClose={onClose}>
      <DialogHead title={t('TV lists')} onBack={() => (form && sources.length > 0 ? setForm(undefined) : dialog.current?.close())} />
      {!form && (
        <>
          <p>{t('The launcher only plays lists you already have. Your passwords stay in the system’s key vault.')}</p>
          <ul className="tv-source-list" data-nav>
            {sources.map((s) => (
              <li key={s.id}>
                <div>
                  <strong>{s.name}</strong>
                  <small className="muted">
                    {s.kind === 'xtream' ? 'Xtream Codes' : 'M3U'} · {t('{0} channels', String(s.channels))}
                    {s.refreshed && ` · ${t('updated {0}', when(s.refreshed))}`}
                    {s.expires && ` · ${t('expires {0}', new Date(s.expires * 1000).toLocaleDateString(locale))}`}
                  </small>
                  {s.error && <small className="tv-error">{s.error}</small>}
                </div>
                <Button size="s" variant="subtle" icon="refresh" busy={refreshing} tip={t('Refresh')} onClick={() => onRefresh(s.id)} />
                <Button size="s" variant="subtle" icon="edit" tip={t('Edit')} onClick={() => edit(s.id)} />
                <Button size="s" variant={removing === s.id ? 'confirm' : 'subtle'} icon="trash" tip={removing === s.id ? t('Click again to remove') : t('Remove')} onClick={() => remove(s.id)} />
              </li>
            ))}
          </ul>
          <div className="actions">
            <Button variant="primary" icon="add" onClick={() => { setForm(EMPTY); setHasPassword(false); setStatus('') }}>{t('Add list')}</Button>
          </div>
          <h3>{t('Playback')}</h3>
          <Choices
            label={t('Buffer')}
            options={[['fast', t('Fast#buffer')], ['balanced', t('Balanced')], ['stable', t('Stable')]]}
            value={prefs.buffer}
            onChoose={(buffer) => onPrefs({ buffer })}
          />
          <p>{t('Fast switches channels sooner; Stable holds up better on a weak connection.')}</p>
          <Choices label={t('Xtream format')} options={[['ts', 'MPEG-TS'], ['m3u8', 'HLS']]} value={prefs.format} onChoose={(format) => onPrefs({ format })} />
          <p>{t('MPEG-TS starts faster. Use HLS only if your provider asks for it.')}</p>
          <label className="check">
            <input type="checkbox" checked={prefs.resume} onChange={(e) => onPrefs({ resume: e.target.checked })} />
            {t('When opening TV, go back to the last channel')}
          </label>
        </>
      )}
      {form && (
        <form onSubmit={(e) => { e.preventDefault(); submit() }}>
          <Choices label={t('Kind')} options={[['xtream', 'Xtream Codes'], ['m3u', t('M3U list')]]} value={form.kind} onChoose={(kind) => change({ kind })} />
          <label htmlFor="tv-name">{t('Name')}</label>
          <input id="tv-name" maxLength={40} value={form.name} placeholder={t('My TV')} onChange={(e) => change({ name: e.target.value })} />
          {form.kind === 'xtream' ? (
            <>
              <label htmlFor="tv-message">{t('Message from the provider (optional)')}</label>
              <textarea id="tv-message" rows={3} value={message} placeholder={t('Paste here the message with server, user and password')} onChange={(e) => paste(e.target.value)} />
              <label htmlFor="tv-server">{t('Server')}</label>
              <input id="tv-server" value={form.server} placeholder="http://exemplo.tv:8080" onChange={(e) => change({ server: e.target.value })} />
              <label htmlFor="tv-user">{t('User')}</label>
              <input id="tv-user" autoComplete="off" value={form.user} onChange={(e) => change({ user: e.target.value })} />
              <label htmlFor="tv-pass">{t('Password')}</label>
              <input id="tv-pass" type="password" autoComplete="off" value={form.pass} placeholder={hasPassword ? t('Unchanged') : ''} onChange={(e) => change({ pass: e.target.value })} />
            </>
          ) : (
            <>
              <label htmlFor="tv-url">{t('List address or file')}</label>
              <input id="tv-url" value={form.url} placeholder="https://… .m3u" onChange={(e) => change({ url: e.target.value })} />
              <label htmlFor="tv-connections">{t('Streams at the same time')}</label>
              <input id="tv-connections" type="number" min={1} max={8} value={form.connections} onChange={(e) => change({ connections: Math.max(1, Number(e.target.value) || 1) })} />
            </>
          )}
          <label htmlFor="tv-guide">{t('Guide (XMLTV), optional')}</label>
          <input id="tv-guide" value={form.guide} placeholder={t('Empty uses the guide from the list or the provider')} onChange={(e) => change({ guide: e.target.value })} />
          <p role="status">{status}</p>
          <div className="actions end">
            <Button variant="subtle" onClick={() => (sources.length > 0 ? setForm(undefined) : dialog.current?.close())}>{t('Cancel')}</Button>
            <Button type="submit" variant="primary" busy={busy}>{form.id ? t('Save') : t('Add and load channels')}</Button>
          </div>
        </form>
      )}
    </dialog>
  )
}
