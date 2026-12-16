import { startTransition, useRef, useState, type WheelEventHandler } from 'react'
import Button from './Button'
import type { Collection } from './api'
import Card, { playLabel, RunningBadge, Star, type ItemActions } from './Card'
import { SOURCE_LABEL, STATUS_LABEL, type Item } from './data'
import { ago, duration } from './format'
import { Title } from './GameDetails'
import Crossfade, { Art } from './Crossfade'
import { AUTO, around } from './library'
import Trailer from './Trailer'
import { useDetails, useReady } from './useDetails'
import { t } from './i18n'

function FeaturedText({ item }: { item: Item }) {
  const { details: d } = useDetails(item, 200)
  const facts = [
    item.console ?? SOURCE_LABEL[item.source],
    item.last && t('Last used: {0}', ago(item.last)),
    item.seconds && t('Time played: {0}', duration(item.seconds)),
    item.status && STATUS_LABEL[item.status],
  ]
  return (
    <>
      <Title item={item} logo={d?.logo} />
      <p className="muted">{item.running && <RunningBadge />}{facts.filter(Boolean).join(' · ')}</p>
      {d?.description && <p className="description">{d.description}</p>}
    </>
  )
}

function Featured({ item, items, actions, onWheel }: { item: Item; items: Item[]; actions: ItemActions; onWheel: WheelEventHandler }) {
  const { details: d } = useDetails(item, 200)
  return (
    <section className="featured dark" data-item={item.id} data-nav onWheel={onWheel}>
      <Art className="hero" src={d?.hero ?? d?.backdrop} hue={item.hue} />
      <Trailer key={item.id} id={item.id} available={d?.trailer} />
      <div className="featured-body">
        <Crossfade id={item.id} className="featured-text">
          {(id) => <FeaturedText item={items.find((i) => i.id === id) ?? item} />}
        </Crossfade>
        <div className="actions">
          <Button variant="primary" icon="play" hint="a" data-start onClick={() => actions.play(item)}>
            {playLabel(item)}
          </Button>
          <Button icon="info" hint="y" onClick={() => actions.open(item)}>{t('Details')}</Button>
          <Button aria-pressed={item.favorite ?? false} onClick={() => actions.favorite(item, !item.favorite)}>
            <Star on={item.favorite} />{item.favorite ? t('Favorite#on') : t('Favorite')}
          </Button>
        </div>
      </div>
    </section>
  )
}

interface Props {
  items: Item[]
  collections: Collection[]
  actions: ItemActions
}

export default function Home(props: Props) {
  if (props.items.length === 0) return <p className="empty">{t('No games yet. Use “Find games” to start.')}</p>
  return <Shelves {...props} />
}

/** Console-style home: one featured game, always in view, and shelves that scroll below it. */
function Shelves({ items, collections, actions }: Props) {
  const rows = useRef<HTMLDivElement>(null)
  const [picked, setPicked] = useState<{ id: string; near: Item[] }>()
  const recent = items.filter((i) => i.last).sort((a, b) => (b.last ?? 0) - (a.last ?? 0))
  const featured =
    items.find((i) => i.id === picked?.id) ?? recent[0] ?? items.find((i) => i.favorite) ?? items.find((i) => i.cover) ?? items[0]
  const shown = useReady(featured, picked?.near)
  const sources = [...new Set(items.map((i) => i.source))]
  const most = AUTO.most(items)
  const shelves = [
    { name: t('Continue playing'), list: recent },
    { name: t('Favorites'), list: items.filter((i) => i.favorite) },
    { name: t('Recently added'), list: AUTO.new(items) },
    { name: t('Most played'), list: most.length > 3 ? most : [] },
    ...collections.map((c) => ({ name: c.name, list: items.filter((i) => c.items.includes(i.id)) })),
    ...sources.map((s) => ({ name: SOURCE_LABEL[s], list: items.filter((i) => i.source === s) })),
  ]
  return (
    <main className="home">
      <Featured item={shown} items={items} actions={actions} onWheel={(e) => rows.current?.scrollBy({ top: e.deltaY, behavior: 'smooth' })} />
      <div className="shelves" data-scroll ref={rows}>
      {shelves.map(({ name, list }, n) => list.length > 0 && (
        <section key={n} aria-label={name}>
          <h2>{name} <small>{list.length}</small></h2>
          <div className="shelf" data-nav>
            {list.map((i, at) => <Card key={i.id} item={i} actions={actions} onFocus={() => startTransition(() => setPicked({ id: i.id, near: around(list, at) }))} />)}
          </div>
        </section>
      ))}
      </div>
    </main>
  )
}
