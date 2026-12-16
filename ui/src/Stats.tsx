import { useEffect, useState } from 'react'
import Button from './Button'
import Back from './Back'
import Recap from './Recap'
import Storage from './Storage'
import { getSessions, type Session } from './api'
import Cover from './Cover'
import type { Item } from './data'
import { duration } from './format'
import SessionList from './SessionList'
import { span, summarize, type Bar, type Period } from './period'
import { t } from './i18n'

const PERIODS: [Period, string][] = [['week', t('Week')], ['month', t('Month')], ['year', t('Year')], ['all', t('Total')]]
const TOP = 10
const TIMELINE = 30

/** Time played in each part of the period. The value appears when pointing at or focusing the bar. */
function Chart({ bars }: { bars: Bar[] }) {
  const [at, setAt] = useState<number>()
  const max = Math.max(...bars.map((b) => b.seconds), 1)
  const shown = at === undefined ? undefined : bars[at]
  // With many bars, not every label fits.
  const step = Math.ceil(bars.length / 16)
  return (
    <figure className="chart">
      <figcaption aria-live="polite">
        {shown ? `${shown.title}: ${shown.seconds ? duration(shown.seconds) : t('nothing played')}` : t('Highest: {0}', duration(max))}
      </figcaption>
      <div className="bars" onMouseLeave={() => setAt(undefined)}>
        {bars.map((b, n) => (
          <button
            key={n}
            className={at === n ? 'on' : ''}
            aria-label={`${b.title}: ${b.seconds ? duration(b.seconds) : t('nothing played')}`}
            onMouseEnter={() => setAt(n)}
            onFocus={() => setAt(n)}
            onBlur={() => setAt(undefined)}
          >
            <i style={{ transform: `scaleY(${b.seconds / max})` }} />
            <small>{n % step === 0 ? b.label : ''}</small>
          </button>
        ))}
      </div>
    </figure>
  )
}

/** Goal of games beaten in the year. */
function Goal({ items, year, goal, onGoal, onOpen }: { items: Item[]; year: number; goal: number; onGoal: (n: number) => void; onOpen: (i: Item) => void }) {
  const beaten = items
    .filter((i) => i.status === 'beaten' && i.finished && new Date(i.finished * 1000).getFullYear() === year)
    .sort((a, b) => (b.finished ?? 0) - (a.finished ?? 0))
  const queue = items.filter((i) => i.status === 'backlog').length
  return (
    <section aria-label={t('Backlog and yearly goal')}>
      <h2>{t('Beaten in ')}{year}</h2>
      <p>
        {beaten.length}{t(' of ')}{goal}{t(' toward the goal. ')}{queue === 1 ? t('1 game in the backlog.') : t('{0} games in the backlog.', queue)}
      </p>
      <progress max={Math.max(goal, 1)} value={Math.min(beaten.length, goal)} aria-label={t('Yearly goal')} />
      <div className="actions">
        <Button icon="minus" onClick={() => onGoal(Math.max(1, goal - 1))} aria-label={t('Lower the goal')}>{t('Goal')}</Button>
        <Button icon="add" onClick={() => onGoal(goal + 1)} aria-label={t('Raise the goal')}>{t('Goal')}</Button>
      </div>
      {beaten.length === 0 && <p className="muted">{t('Set a game’s status to “Beaten” on its page to list it here.')}</p>}
      <div className="beaten">
        {beaten.map((i) => (
          <button key={i.id} title={i.name} aria-label={i.name} onClick={() => onOpen(i)}><Cover item={i} /></button>
        ))}
      </div>
    </section>
  )
}

interface Props {
  items: Item[]
  goal: number
  onGoal: (goal: number) => void
  onOpen: (item: Item) => void
  onBack: () => void
  onError: (e: unknown) => void
}

/** Stats: how much, when and what was played. */
export default function Stats({ items, goal, onGoal, onOpen, onBack, onError }: Props) {
  const [sessions, setSessions] = useState<Session[]>()
  const [period, setPeriod] = useState<Period>('week')
  const [offset, setOffset] = useState(0)
  /** Other screens of this section, in place of the period summary. */
  const [page, setPage] = useState<'recap' | 'disk'>()
  // The list changes when a game closes or a session is corrected.
  useEffect(() => {
    getSessions().then(setSessions, onError)
  }, [items, onError])
  if (!sessions) return null
  const steps = page ? page === 'recap' : period !== 'all'
  const range = span(period, offset, sessions)
  const sum = summarize(sessions, period, range)
  const find = (id: string) => items.find((i) => i.id === id || i.copies?.some((c) => c.id === id))
  const nameOf = (id: string) => find(id)?.name ?? t('Game not in the library')
  return (
    <main className="stats-page">
      <nav className="chips bar" data-nav aria-label={t('Period')}>
        <Back onClick={() => (page ? setPage(undefined) : onBack())} />
        {PERIODS.map(([p, label]) => (
          <button
            key={p}
            aria-pressed={!page && p === period}
            className={!page && p === period ? 'on' : ''}
            onClick={() => {
              setPage(undefined)
              setPeriod(p)
              setOffset(0)
            }}
          >
            {label}
          </button>
        ))}
        <button
          aria-pressed={page === 'recap'}
          className={page === 'recap' ? 'on' : ''}
          onClick={() => {
            setPage('recap')
            setOffset(0)
          }}
        >
          {t('Year in review')}
        </button>
        <button aria-pressed={page === 'disk'} className={page === 'disk' ? 'on' : ''} onClick={() => setPage('disk')}>{t('Disk space')}</button>
        <span className="gap" />
        {steps && <Button size="s" variant="subtle" icon="previous" onClick={() => setOffset(offset + 1)}>{t('Previous')}</Button>}
        {steps && <Button size="s" variant="subtle" icon="next" disabled={offset === 0} onClick={() => setOffset(offset - 1)}>{t('Next#period')}</Button>}
      </nav>
      <div className="stats-body">
        {page && (
          <section data-nav>
            {page === 'recap' ? (
              <Recap sessions={sessions} items={items} year={new Date().getFullYear() - offset} onOpen={onOpen} />
            ) : (
              <Storage items={items} onOpen={onOpen} onError={onError} />
            )}
          </section>
        )}
        {!page && <section data-nav>
          <h2>{range.label}</h2>
          <dl className="stats">
            <div><dt>{t('Time played')}</dt><dd>{sum.seconds ? duration(sum.seconds) : t('Nothing yet')}</dd></div>
            <div><dt>{t('Games')}</dt><dd>{sum.games.length}</dd></div>
            <div><dt>{t('Sessions')}</dt><dd>{sum.sessions.length}</dd></div>
            <div><dt>{t('Days played')}</dt><dd>{sum.days}</dd></div>
          </dl>
          {sum.seconds > 0 && <Chart bars={sum.bars} />}
          {sum.games.length > 0 && <h2>{t('Most played')}</h2>}
          <ol className="top-games">
            {sum.games.slice(0, TOP).map((g) => {
              const item = find(g.id)
              return (
                <li key={g.id}>
                  <button disabled={!item} onClick={() => item && onOpen(item)}>
                    {item && <Cover item={item} />}
                    <span>
                      {nameOf(g.id)}
                      <i style={{ transform: `scaleX(${g.seconds / (sum.games[0].seconds || 1)})` }} />
                    </span>
                    <small>{g.seconds ? duration(g.seconds) : t('Not tracked')}</small>
                  </button>
                </li>
              )
            })}
          </ol>
          {sum.sessions.length > 0 && <h2>{t('Sessions')}</h2>}
          <SessionList
            sessions={sum.sessions.slice(0, TIMELINE)}
            nameOf={nameOf}
            running={items.filter((i) => i.running).map((i) => i.id)}
            onError={onError}
          />
          {sum.sessions.length > TIMELINE && <p className="muted">{t('Showing the ')}{TIMELINE}{t(' most recent. Choose a shorter period to see the others.')}</p>}
          {sum.sessions.length === 0 && <p className="muted">{t('Only what you open through the launcher is counted.')}</p>}
        </section>}
        <div data-nav>
          <Goal items={items} year={new Date().getFullYear()} goal={goal} onGoal={onGoal} onOpen={onOpen} />
        </div>
      </div>
    </main>
  )
}
