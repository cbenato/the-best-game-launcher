import { useCallback, useEffect, useState } from 'react'
import {
  addDiary, backupSaves, deleteDiary, getExtras, getManual, openManual, setManual, pickFile, restoreSaves, setExtra,
  type Achievement, type Extra, type Extras,
} from './api'
import Button from './Button'
import type { Item } from './data'
import { ago, duration, size } from './format'
import { knownExtras } from './useDetails'
import { locale, t } from './i18n'
import TimeToBeat from './TimeToBeat'

const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? ''

/** A game's extras and the function that fetches them again. */
export function useExtras(item: Item, onError: (e: unknown) => void) {
  const [state, setState] = useState<{ id: string; extras: Extras }>()
  const load = useCallback(
    () =>
      getExtras(item.id).then((extras) => {
        knownExtras.set(item.id, extras)
        setState({ id: item.id, extras })
      }, onError),
    [item.id, onError],
  )
  useEffect(() => {
    load()
  }, [load])
  return { extras: state?.id === item.id ? state.extras : knownExtras.get(item.id), load }
}

interface Props {
  item: Item
  extras: Extras
  load: () => void
  onError: (e: unknown) => void
}

function Medal({ a }: { a: Achievement }) {
  return (
    <li title={a.description}>
      {a.icon && <img src={a.icon} alt="" loading="lazy" className={a.unlocked ? '' : 'locked'} />}
      <span>
        {a.name}
        <small>{a.description || t('Secret achievement')}</small>
        <small>{a.unlocked ? `${ago(a.unlocked)} · ` : ''}{a.rarity.toLocaleString(locale, { maximumFractionDigits: 1 })}{t('% of players have it')}</small>
      </span>
    </li>
  )
}

/** Achievements the Steam client keeps on this PC. */
export function AchievementList({ extras }: { extras: Extras }) {
  const a = extras.achievements
  if (!a) return null
  return (
    <section>
      <h3>{t('Achievements')}</h3>
      <p>{a.done}{t(' of ')}{a.total}</p>
      <progress max={a.total} value={a.done} aria-label={t('Achievements')} />
      {a.unlocked.length > 0 && <><h4>{t('Latest')}</h4><ul className="medals">{a.unlocked.slice(0, 6).map((x) => <Medal key={x.name} a={x} />)}</ul></>}
      {a.next.length > 0 && <><h4>{t('Up next')}</h4><ul className="medals">{a.next.slice(0, 6).map((x) => <Medal key={x.name} a={x} />)}</ul></>}
      <p className="muted">{t('Read from Steam on this PC. They update when you open the game’s page in Steam.')}</p>
    </section>
  )
}

/** Free note and dated diary. */
export function Notes({ item, extras, load, onError }: Props) {
  const [note, setNote] = useState(extras.note)
  const [text, setText] = useState('')
  const [confirming, setConfirming] = useState<number>()
  const run = (action: Promise<void>) => action.then(load, onError)
  return (
    <section>
      <h3>{t('Notes and journal')}</h3>
      <textarea
        aria-label={t('Notes')}
        placeholder={t('Tips, level codes, where you left off…')}
        rows={3}
        value={note}
        onChange={(e) => setNote(e.target.value)}
        onBlur={() => note !== extras.note && run(setExtra(item.id, { ...pick(extras), note }))}
      />
      <form
        className="field"
        onSubmit={(e) => {
          e.preventDefault()
          run(addDiary(item.id, text)).then(() => setText(''))
        }}
      >
        <input aria-label={t('New journal entry')} placeholder={t('What happened today?')} value={text} onChange={(e) => setText(e.target.value)} />
        <Button icon="add" type="submit" disabled={!text.trim()}>{t('Add to journal')}</Button>
      </form>
      <ul className="diary">
        {extras.diary.map((d) => (
          <li key={d.id}>
            <small>{ago(d.at)}</small>
            <span>{d.text}</span>
            <Button
              size="s"
              icon="trash"
              variant={confirming === d.id ? 'confirm' : 'danger'}
              aria-label={t('Delete the entry {0}', d.text.slice(0, 30))}
              onBlur={() => setConfirming(undefined)}
              onClick={() => (confirming === d.id ? run(deleteDiary(d.id)) : setConfirming(d.id))}
            >
              {confirming === d.id ? t('Confirm deletion') : t('Delete')}
            </Button>
          </li>
        ))}
      </ul>
    </section>
  )
}

const pick = ({ note, estimate, before, after }: Extra): Extra => ({ note, estimate, before, after })

/** Time to beat, programs before and after the game, and saves. */
export function Adjust({ item, extras, load, onError }: Props) {
  const [hours, setHours] = useState(extras.estimate ? String(extras.estimate / 60) : '')
  const [message, setMessage] = useState('')
  const [confirming, setConfirming] = useState(false)
  const [manual, setPath] = useState<string | null>(null)
  useEffect(() => {
    getManual(item.id).then(setPath, () => undefined)
  }, [item.id])
  const choose = (path: string | null) => setManual(item.id, path).then(() => getManual(item.id)).then(setPath).catch(onError)
  const save = (change: Partial<Extra>) => setExtra(item.id, { ...pick(extras), ...change }).then(load, onError)
  const saves = async (action: typeof backupSaves, done: string) => {
    setConfirming(false)
    setMessage(t('Talking to Ludusavi…'))
    try {
      setMessage(`${done} ${size(await action(item.id))}.`)
    } catch (e) {
      setMessage(String(e))
    }
  }
  const script = (key: 'before' | 'after', label: string) => (
    <li>
      <span>{label}<small>{extras[key] ? fileName(extras[key]) : t('Nothing')}</small></span>
      <Button onClick={() => pickFile('script').then((path) => (path ? save({ [key]: path }) : undefined), onError)}>{t('Choose')}</Button>
      {extras[key] && <Button icon="close" variant="subtle" onClick={() => save({ [key]: null })}>{t('Remove')}</Button>}
    </li>
  )
  const left = extras.estimate ? extras.estimate * 60 - (item.seconds ?? 0) : 0
  return (
    <section>
      <h3>{t('Time to beat')}</h3>
      <TimeToBeat
        item={item}
        onError={onError}
        onGoal={(minutes) => {
          setHours(String(minutes / 60))
          save({ estimate: minutes })
        }}
      />
      <h4>{t('My goal')}</h4>
      <form
        className="field"
        onSubmit={(e) => {
          e.preventDefault()
          const value = Number(hours.replace(',', '.'))
          save({ estimate: value > 0 ? Math.round(value * 60) : null })
        }}
      >
        <input aria-label={t('Hours to beat')} inputMode="decimal" placeholder={t('Hours')} value={hours} onChange={(e) => setHours(e.target.value)} />
        <Button type="submit">{t('Save')}</Button>
      </form>
      {extras.estimate && (
        <>
          <progress max={extras.estimate * 60} value={Math.min(item.seconds ?? 0, extras.estimate * 60)} aria-label={t('Progress to beat the game')} />
          <p className="muted">{left > 0 ? t('About {0} left.', duration(left)) : t('You are past the estimated time.')}</p>
        </>
      )}
      <h3>{t('When opening and closing')}</h3>
      <ul className="rows">
        {script('before', t('Run before the game'))}
        {script('after', t('Run after the game'))}
      </ul>
      <h3>{t('Manual')}</h3>
      <ul className="rows">
        <li>
          <span>{t('PDF manual')}<small>{manual ? fileName(manual) : t('Nothing')}</small></span>
          {manual && <Button icon="external" onClick={() => openManual(item.id).catch(onError)}>{t('Open')}</Button>}
          <Button onClick={() => pickFile('manual').then((path) => (path ? choose(path) : undefined), onError)}>{t('Choose')}</Button>
          {manual && <Button icon="close" variant="subtle" onClick={() => choose(null)}>{t('Remove')}</Button>}
        </li>
      </ul>
      <h3>{t('Saves')}</h3>
      {extras.saves ? (
        <div className="actions">
          <Button icon="save" onClick={() => saves(backupSaves, t('Saves copied:'))}>{t('Back up')}</Button>
          <Button variant={confirming ? 'confirm' : 'secondary'} icon="undo" onBlur={() => setConfirming(false)} onClick={() => (confirming ? saves(restoreSaves, t('Saves restored:')) : setConfirming(true))}>
            {confirming ? t('Confirm: replace the current saves') : t('Restore the latest backup')}
          </Button>
        </div>
      ) : (
        <p className="muted">{t('Save backups use Ludusavi, a free program that is not on this PC.')}</p>
      )}
      <p role="status">{message}</p>
    </section>
  )
}
