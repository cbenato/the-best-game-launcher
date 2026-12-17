import { useEffect, useState } from 'react'
import { getTimeToBeat, openTimeToBeat, searchTimeToBeat, setTimeToBeat, type BeatGame, type TimeToBeat as Times } from './api'
import Button from './Button'
import type { Item } from './data'
import { hours } from './format'
import { t, translateCore } from './i18n'

const label = (g: BeatGame) => (g.year ? `${g.name} (${g.year})` : g.name)

/** Times from IGDB, with a way to pick the right game when the guess is wrong. */
export default function TimeToBeat({ item, onGoal, onError }: { item: Item; onGoal: (minutes: number) => void; onError: (e: unknown) => void }) {
  const [state, setState] = useState<{ id: string; times: Times | null }>()
  const [busy, setBusy] = useState(false)
  const [picking, setPicking] = useState(false)
  const [words, setWords] = useState(item.name)
  const [found, setFound] = useState<BeatGame[]>()
  const [message, setMessage] = useState('')

  useEffect(() => {
    let live = true
    // Without internet nothing is shown and nothing fails.
    getTimeToBeat(item.id).then(
      (times) => live && setState({ id: item.id, times }),
      (e) => {
        if (!live) return
        setState({ id: item.id, times: null })
        setMessage(translateCore(String(e)))
      },
    )
    return () => {
      live = false
    }
  }, [item.id])
  const times = state?.id === item.id ? state.times : undefined
  const game = times?.game

  const refresh = () => {
    setBusy(true)
    setMessage('')
    getTimeToBeat(item.id, true)
      .then((times) => setState({ id: item.id, times }), (e) => setMessage(translateCore(String(e))))
      .finally(() => setBusy(false))
  }
  const search = () => {
    setBusy(true)
    setMessage('')
    searchTimeToBeat(words)
      .then((games) => {
        setFound(games)
        if (!games.length) setMessage(t('Nothing found. Try fewer words.'))
      }, (e) => setMessage(translateCore(String(e))))
      .finally(() => setBusy(false))
  }
  const choose = (chosen: BeatGame | null, forget = false) =>
    setTimeToBeat(item.id, chosen, forget)
      .then(() => {
        setPicking(false)
        setFound(undefined)
        setMessage('')
        return forget ? refresh() : setState({ id: item.id, times: { game: chosen, chosen: true, checked: Date.now() / 1000 } })
      })
      .catch(onError)

  if (times === undefined) return <p className="muted" role="status">{t('Asking IGDB…')}</p>

  return (
    <div className="beat">
      {game ? (
        <>
          <dl className="stats">
            <div><dt>{t('Main story')}</dt><dd>{hours(game.main)}</dd></div>
            <div><dt>{t('Main + extras')}</dt><dd>{hours(game.extra)}</dd></div>
            <div><dt>{t('Completionist')}</dt><dd>{hours(game.full)}</dd></div>
          </dl>
          <p className="muted">
            {game.reports > 0 ? t('From IGDB, reported by {0} players: {1}', game.reports, label(game)) : t('IGDB has no times for {0} yet.', label(game))}
          </p>
        </>
      ) : (
        <p className="muted">{times ? t('Not found on IGDB.') : message ? null : t('Times from IGDB show up here when the PC is online.')}</p>
      )}
      <div className="actions">
        {game && game.main > 0 && <Button icon="check" onClick={() => onGoal(Math.round(game.main / 60))}>{t('Use the main story as my goal')}</Button>}
        <Button icon="search" onClick={() => setPicking(!picking)}>{game ? t('Not this game?') : t('Find the game')}</Button>
        <Button icon="refresh" variant="subtle" busy={busy && !picking} onClick={refresh}>{t('Update')}</Button>
        <Button icon="external" variant="subtle" onClick={() => openTimeToBeat(item.id).catch(onError)}>{t('Open on How Long To Beat')}</Button>
      </div>
      {picking && (
        <>
          <form
            className="field"
            onSubmit={(e) => {
              e.preventDefault()
              search()
            }}
          >
            <input aria-label={t('Game name on IGDB')} value={words} onChange={(e) => setWords(e.target.value)} />
            <Button type="submit" icon="search" busy={busy} disabled={!words.trim()}>{t('Search')}</Button>
          </form>
          {found && found.length > 0 && (
            <ul className="rows">
              {found.map((g) => (
                <li key={g.id}>
                  <span>{label(g)}<small>{[g.platforms, g.main ? `${t('Main story')}: ${hours(g.main)}` : ''].filter(Boolean).join(' · ')}</small></span>
                  <Button size="s" variant={g.id === game?.id ? 'primary' : 'secondary'} onClick={() => choose(g)}>{t('Choose')}</Button>
                </li>
              ))}
            </ul>
          )}
          <div className="actions">
            <Button variant="subtle" onClick={() => choose(null)}>{t('It is not on IGDB')}</Button>
            {times?.chosen && <Button variant="subtle" icon="undo" onClick={() => choose(null, true)}>{t('Guess from the name again')}</Button>}
          </div>
        </>
      )}
      {message && <p role="status" className="muted">{message}</p>}
    </div>
  )
}
