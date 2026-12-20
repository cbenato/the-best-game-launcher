import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import Back from './Back'
import { createCollection, openFolder, setInCollection, type Collection } from './api'
import { playLabel, RunningBadge, Star, type ItemActions } from './Card'
import Cover from './Cover'
import { canInstall, SOURCE_LABEL, STATUS_LABEL, type Item, type Status } from './data'
import Copies from './Copies'
import { AchievementList, Adjust, Notes, useExtras } from './GameExtras'
import { related } from './library'
import type { Field } from './prefs'
import { ago, duration, size } from './format'
import SessionList from './SessionList'
import { Art } from './Crossfade'
import Trailer from './Trailer'
import { useDetails } from './useDetails'
import { t } from './i18n'

export interface LibraryProps {
  actions: ItemActions
  /** The visible library, to join copies and find similar games. */
  items: Item[]
  pins: string[]
  hiddenFields: Field[]
  collections: Collection[]
  onCollections: () => void
  onError: (e: unknown) => void
}

interface Props extends LibraryProps {
  item: Item
  delay?: number
}

/** The game's logo or, without it, the name. */
export function Title({ item, logo }: { item: Item; logo?: string | null }) {
  const [broken, setBroken] = useState('')
  return (
    <h2 className="title">
      {logo && broken !== logo ? <img src={logo} alt={item.name} onError={() => setBroken(logo)} /> : item.name}
    </h2>
  )
}

/** Large screenshots, one at a time. */
function Viewer({ shots, start, onClose }: { shots: string[]; start: number; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [at, setAt] = useState(start)
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  const go = (step: number) => setAt((n) => (n + step + shots.length) % shots.length)
  return (
    <dialog
      ref={dialog}
      className="viewer dark"
      aria-label={t('Screenshots')}
      onClose={onClose}
      onKeyDown={(e) => {
        if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
        // The arrows change the image, instead of moving between the buttons.
        e.stopPropagation()
        e.preventDefault()
        go(e.key === 'ArrowRight' ? 1 : -1)
      }}
    >
      <img src={shots[at]} alt={t('Screenshot {0} of {1}', at + 1, shots.length)} />
      <div className="actions">
        <Button icon="next" onClick={() => go(1)}>{t('Next')}</Button>
        <Button icon="previous" onClick={() => go(-1)}>{t('Previous')}</Button>
        <span>{at + 1}{t(' of ')}{shots.length}</span>
        <Button icon="close" hint="b" onClick={() => dialog.current?.close()}>{t('Close')}</Button>
      </div>
    </dialog>
  )
}

/** Playing, beaten, backlog or abandoned. Clicking the current one clears the status. */
function StatusPicker({ item, actions }: { item: Item; actions: ItemActions }) {
  const day = item.finished ? new Date(item.finished * 1000).toLocaleDateString('sv-SE') : ''
  return (
    <section>
      <h3>{t('Status')}</h3>
      <div className="chips">
        {(Object.keys(STATUS_LABEL) as Status[]).map((s) => (
          <button
            key={s}
            aria-pressed={item.status === s}
            className={item.status === s ? 'on' : ''}
            onClick={() => actions.status(item, item.status === s ? null : s, s === 'beaten' ? Math.floor(Date.now() / 1000) : undefined)}
          >
            {STATUS_LABEL[s]}
          </button>
        ))}
        {item.status === 'beaten' && (
          <label>
            {t('on')}{' '}
            <input
              type="date"
              value={day}
              onChange={(e) => e.target.value && actions.status(item, 'beaten', new Date(`${e.target.value}T12:00`).getTime() / 1000)}
            />
          </label>
        )}
      </div>
    </section>
  )
}

function Collections({ item, collections, onCollections, onError }: Omit<LibraryProps, 'actions' | 'items' | 'pins' | 'hiddenFields'> & { item: Item }) {
  const [name, setName] = useState<string>()
  const run = async (action: () => Promise<unknown>) => {
    try {
      await action()
      setName(undefined)
      onCollections()
    } catch (e) {
      onError(e)
    }
  }
  return (
    <section>
      <h3>{t('Collections')}</h3>
      <div className="chips">
        {collections.map((c) => {
          const on = c.items.includes(item.id)
          return (
            <button key={c.id} aria-pressed={on} className={on ? 'on' : ''} onClick={() => run(() => setInCollection(c.id, item.id, !on))}>
              {c.name}
            </button>
          )
        })}
        {name === undefined ? (
          <Button size="s" variant="subtle" icon="add" onClick={() => setName('')}>{t('New collection')}</Button>
        ) : (
          <form
            className="field"
            onSubmit={(e) => {
              e.preventDefault()
              run(async () => setInCollection(await createCollection(name), item.id, true))
            }}
          >
            <input autoFocus aria-label={t('Collection name')} placeholder={t('Collection name')} maxLength={40} value={name} onChange={(e) => setName(e.target.value)} />
            <Button type="submit" variant="primary" disabled={!name.trim()}>{t('Create')}</Button>
          </form>
        )}
      </div>
    </section>
  )
}

/** Everything about a game. Used on the full page and in the Focus view panel. */
export default function GameDetails({ item, items, pins, hiddenFields, actions, collections, onCollections, onError, delay }: Props) {
  const { details: d, loading, error } = useDetails(item, delay)
  const { extras, load } = useExtras(item, onError)
  const shows = (f: Field) => !hiddenFields.includes(f)
  const similar = shows('related') ? related(item, items) : []
  const [shot, setShot] = useState<number>()
  const facts: [string, string | 0 | undefined | null][] = [
    [t('Genre'), d?.genres.join(', ')],
    [t('Developer'), d?.developers.join(', ')],
    [t('Publisher'), d?.publishers.join(', ')],
    [t('Release date'), d?.release],
    ['Metacritic', d?.score && String(d.score)],
    [item.console ? t('Console') : t('Store'), item.console ?? SOURCE_LABEL[item.source]],
    [t('Size'), d?.size && size(d.size)],
    [t('Folder'), d?.folder],
    ...(item.fields ?? []),
  ]

  return (
    <div className="details dark" data-item={item.id}>
      {d?.backdrop && <img key={d.backdrop} className="backdrop" src={d.backdrop} alt="" decoding="sync" />}
      <Art className="hero" src={d?.hero ?? d?.backdrop} hue={item.hue} />
      <Trailer key={item.id} id={item.id} available={d?.trailer} />
      <div className="details-body">
        <Cover item={item} />
        <div className="info">
          <div data-top>
            <Title item={item} logo={d?.logo} />
            <div className="actions">
              <Button variant="primary" size="l" icon={item.missing ? 'install' : 'play'} data-play aria-busy={item.starting} disabled={item.missing && !canInstall(item)} onClick={() => (item.missing ? actions.install : actions.play)(item)}>
                {canInstall(item) ? t('Install') : item.missing ? t('Not installed') : playLabel(item)}
              </Button>
              <Button aria-pressed={item.favorite ?? false} onClick={() => actions.favorite(item, !item.favorite)}>
                <Star on={item.favorite} />{item.favorite ? t('Favorite#on') : t('Favorite')}
              </Button>
              <Button icon="pin" aria-pressed={pins.includes(item.id)} onClick={() => actions.pin(item)}>{pins.includes(item.id) ? t('Pinned') : t('Pin')}</Button>
              <Button icon="edit" onClick={() => actions.edit(item)}>{t('Edit')}</Button>
              <Button icon={item.hidden ? 'eye' : 'hide'} onClick={() => actions.hide(item)}>{item.hidden ? t('Unhide') : t('Hide')}</Button>
            </div>
            {item.owned && <p className="muted">{t('This game is in your account but not on this PC. The Install button opens the store, which confirms and downloads it.')}</p>}
            {item.missing && !item.owned && (
              <p className="muted">
                {t('This game is no longer on this PC. Its time, edits and collections are kept.')}{' '}
                <button className="link" onClick={() => actions.remove(item)}>{t('Remove from library')}</button>
              </p>
            )}
            {item.running && <p><RunningBadge /></p>}
            <dl className="stats">
              <div><dt>{t('Last used')}</dt><dd>{item.last ? ago(item.last) : t('Never')}</dd></div>
              <div><dt>{t('Time played')}</dt><dd>{item.seconds ? duration(item.seconds) : t('No record')}</dd></div>
            </dl>
          </div>
          {shows('description') && d?.description && <p className="description">{d.description}</p>}
          {loading && !d && <p className="description muted" role="status">{t('Getting details…')}</p>}
          {error && <p className="muted" role="status">{t('Could not get the details: ')}{error}</p>}
          {shows('shots') && d && d.shots.length > 0 && (
            <div className="shots">
              {d.shots.map((s, n) => (
                <button key={s} aria-label={t('Open screenshot {0}', n + 1)} onClick={() => setShot(n)}>
                  <img src={s} alt="" loading="lazy" />
                </button>
              ))}
            </div>
          )}
          {shows('facts') && <dl className="facts">
            {facts.map(([name, value]) => value && (
              <div key={name}><dt>{name}</dt><dd>{value}</dd></div>
            ))}
          </dl>}
          {d?.folder && (
            <div className="actions">
              <Button icon="folder" onClick={() => openFolder(item.id).catch(onError)}>{t('Open folder')}</Button>
            </div>
          )}
          {shows('status') && <StatusPicker item={item} actions={actions} />}
          {extras && shows('achievements') && <AchievementList extras={extras} />}
          {extras && shows('notes') && <Notes key={`n${item.id}`} item={item} extras={extras} load={load} onError={onError} />}
          {extras && shows('adjust') && <Adjust key={`a${item.id}`} item={item} extras={extras} load={load} onError={onError} />}
          {shows('collections') && <Collections key={item.id} item={item} collections={collections} onCollections={onCollections} onError={onError} />}
          {shows('copies') && <Copies key={`c${item.id}`} item={item} items={items} actions={actions} onChange={onCollections} onError={onError} />}
          {d && shows('history') && (
            <section>
              <h3>{t('History')}</h3>
              <SessionList key={item.id} sessions={d.sessions} addTo={item.id} running={item.running ? [item.id] : []} onError={onError} />
            </section>
          )}
          {similar.length > 0 && (
            <section>
              <h3>{t('Similar games')}</h3>
              <div className="similar">
                {similar.map((i) => (
                  <button key={i.id} onClick={() => actions.open(i)}><Cover item={i} /><span>{i.name}</span></button>
                ))}
              </div>
            </section>
          )}
        </div>
      </div>
      {d && shot !== undefined && <Viewer shots={d.shots} start={shot} onClose={() => setShot(undefined)} />}
    </div>
  )
}

/** The full page. It is a modal dialog: Esc and the B button go back. */
export function GamePage({ onClose, ...props }: Omit<Props, 'delay'> & { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    dialog.current?.showModal()
    dialog.current?.querySelector<HTMLElement>('[data-play]')?.focus({ preventScroll: true })
  }, [])
  return (
    <dialog ref={dialog} className="page" data-scroll aria-label={props.item.name} onClose={(e) => {
      // React forwards the close of the screenshots, which live in here.
      if (e.target === e.currentTarget) onClose()
    }}>
      <div className="page-back"><Back onClick={() => dialog.current?.close()} /></div>
      <GameDetails {...props} />
    </dialog>
  )
}
