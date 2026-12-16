import { useState } from 'react'
import { RunningBadge } from './Card'
import Cover from './Cover'
import Crossfade from './Crossfade'
import { around } from './library'
import { useReady } from './useDetails'
import { canInstall, SOURCE_LABEL, type Item } from './data'
import { ago } from './format'
import GameDetails, { type LibraryProps } from './GameDetails'
import { t } from './i18n'

/** Focus view: the list on the left and everything about the chosen game on the right. */
export default function FocusView({ list, ...rest }: LibraryProps & { list: Item[] }) {
  const { install } = rest.actions
  const play = (i: Item) => (canInstall(i) ? install(i) : i.missing || rest.actions.play(i))
  const [wanted, setWanted] = useState<string>()
  const current = list.find((i) => i.id === wanted) ?? list[0]
  // The list moves right away; the panel changes when the new game is ready.
  const shown = useReady(current, around(list, list.indexOf(current)))
  return (
    <main className="focus-view">
      <div className="list" data-nav>
        {list.map((i) => (
          <article
            key={i.id}
            className={i.id === current.id ? 'row on' : 'row'}
            data-missing={i.missing || undefined}
            data-card={i.id}
            tabIndex={0}
            aria-label={i.name}
            onFocus={() => setWanted(i.id)}
            onClick={() => setWanted(i.id)}
            onDoubleClick={() => play(i)}
          >
            <Cover item={i} />
            <span>
              {i.name}
              {i.running && <RunningBadge />}
              <small>{[i.console ?? SOURCE_LABEL[i.source], i.last && ago(i.last)].filter(Boolean).join(' · ')}</small>
            </span>
            {/* Enter and the A button use this one. */}
            <button className="play" hidden tabIndex={-1} aria-label={t('Play {0}', i.name)} disabled={i.missing && !canInstall(i)} onClick={() => play(i)} />
          </article>
        ))}
      </div>
      <Crossfade id={shown.id} className="panes" layer={(on) => ({ className: 'pane', 'data-scroll': '', 'data-nav': on ? '' : undefined })}>
        {(id) => <GameDetails item={list.find((i) => i.id === id) ?? shown} delay={150} {...rest} />}
      </Crossfade>
    </main>
  )
}
