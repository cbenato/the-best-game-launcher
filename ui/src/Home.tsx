import { startTransition, useRef, useState, type ReactNode, type WheelEventHandler } from 'react'
import Button from './Button'
import { openStreaming, type Collection } from './api'
import { ChannelTile, LaunchTile, tvRow, useArt, useHomeTv, useStreaming } from './HomeRows'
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
          <Button variant="primary" icon="play" hint="a" data-start aria-busy={item.starting} onClick={() => actions.play(item)}>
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
  /** Streaming services the person took off the home screen. */
  hiddenApps: string[]
  /** Plays a live channel in full screen. */
  onWatch: (key: string) => void
  /** Opens a section of the launcher: every game, live TV or the emulators. */
  onSection: (section: 'all' | 'tv' | 'emulator') => void
  onAddApp: () => void
  onError: (e: unknown) => void
}

export default function Home(props: Props) {
  if (props.items.length === 0) return <p className="empty">{t('No games yet. Use “Find games” to start.')}</p>
  return <Shelves {...props} />
}

interface Shelf {
  name: string
  hint?: string
  /** Wide tiles (TV and apps) instead of covers. */
  wide?: boolean
  /** One line that slides sideways. */
  strip?: boolean
  /** Covers in one line that slides sideways. */
  row?: boolean
  count: number
  children: ReactNode
}

/** TV-style home: one featured game, always in view, and rows of games, channels and apps that scroll below it. */
function Shelves({ items, collections, actions, hiddenApps, onWatch, onSection, onAddApp, onError }: Props) {
  const rows = useRef<HTMLDivElement>(null)
  const [picked, setPicked] = useState<{ id: string; near: Item[] }>()
  const tv = useHomeTv()
  const services = useStreaming().filter((a) => !hiddenApps.includes(a.id))
  const ownApps = items.filter((i) => i.source === 'manual' && (i.kind === 'app' || i.kind === 'site') && !i.hidden)
  const games = items.filter((i) => !ownApps.includes(i))
  const recent = games.filter((i) => i.last).sort((a, b) => (b.last ?? 0) - (a.last ?? 0))
  const featured =
    items.find((i) => i.id === picked?.id) ?? recent[0] ?? items.find((i) => i.favorite) ?? items.find((i) => i.cover) ?? items[0]
  const shown = useReady(featured, picked?.near)
  const sources = [...new Set(games.map((i) => i.source))].filter((s) => s !== 'emulator')
  const consoles = [...new Set(games.flatMap((i) => (i.source === 'emulator' && i.console ? [i.console] : [])))].sort()
  const most = AUTO.most(games)
  const byUse = [...recent, ...most, ...games.filter((i) => i.favorite), ...games]
  const gamesArt = useArt(byUse.filter((i) => i.source !== 'emulator'))
  const consoleCovers = byUse.filter((i) => i.source === 'emulator' && i.cover).flatMap((i) => i.cover ?? []).filter((c, n, all) => all.indexOf(c) === n).slice(0, 3)
  const pick = (list: Item[], at: number) => startTransition(() => setPicked({ id: list[at].id, near: around(list, at) }))
  const cards = (list: Item[]) => list.map((i, at) => <Card key={i.id} item={i} actions={actions} onFocus={() => pick(list, at)} />)

  // Games and channels in one row, by when they were last used.
  const watched = [...tv.watched].flatMap(([key, at]) => {
    const channel = tv.channels.find((c) => c.key === key)
    return channel ? [{ at, channel }] : []
  })
  const resume = [
    ...recent.map((item) => ({ at: item.last ?? 0, item })),
    ...(tv.ready ? watched.slice(0, 6) : []),
  ].sort((a, b) => b.at - a.at)
  const channels = tv.ready ? tvRow(tv) : []
  const open = (id: string) => openStreaming(id).catch(onError)

  const shelves: Shelf[] = [
    {
      name: t('Apps and sections'),
      hint: '',
      strip: true,
      count: 1,
      children: (
        <>
          <LaunchTile glyph="games" art={gamesArt} name={t('Games')} detail={t('{0} in the library', games.filter((i) => i.source !== 'emulator').length)} onOpen={() => onSection('all')} />
          <LaunchTile glyph="tv" name={t('Live TV')} detail={tv.ready ? t('{0} channels', tv.channels.length) : t('Add your IPTV list')} onOpen={() => onSection('tv')} />
          {consoles.length > 0 && <LaunchTile glyph="consoles" covers={consoleCovers} name={t('Emulators')} detail={t('{0} consoles', consoles.length)} onOpen={() => onSection('emulator')} />}
          {services.map((a) => <LaunchTile key={a.id} id={a.id} art={a.art} logo={a.icon} name={a.name} detail={a.app ? t('Windows app') : t('Site')} onOpen={() => open(a.id)} />)}
          {ownApps.map((i) => (
            <LaunchTile key={i.id} card={i.id} name={i.name} detail={i.kind === 'site' ? t('Site') : t('App')} onOpen={() => actions.play(i)} />
          ))}
          <LaunchTile glyph="add" name={t('Add app')} detail={t('A program or a site')} onOpen={onAddApp} />
        </>
      ),
    },
    {
      name: t('Continue'),
      row: true,
      count: resume.length,
      children: resume.map((r) =>
        'item' in r
          ? <Card key={r.item.id} item={r.item} actions={actions} onFocus={() => pick(recent, recent.indexOf(r.item))} />
          : <ChannelTile key={r.channel.key} tall channel={r.channel} shows={tv.shows} now={tv.now} onPlay={() => onWatch(r.channel.key)} />,
      ),
    },
    {
      name: t('Live TV'),
      hint: channels.some((c) => c.favorite) ? t('Favorite channels') : t('Watched recently'),
      wide: true,
      count: channels.length,
      children: channels.map((c) => <ChannelTile key={c.key} channel={c} shows={tv.shows} now={tv.now} onPlay={() => onWatch(c.key)} />),
    },
    ...([
      [t('Favorites'), games.filter((i) => i.favorite)],
      [t('Recently added'), AUTO.new(games)],
      [t('Most played'), most.length > 3 ? most : []],
      ...collections.map((c) => [c.name, games.filter((i) => c.items.includes(i.id))]),
      ...sources.map((s) => [SOURCE_LABEL[s], games.filter((i) => i.source === s)]),
      ...consoles.map((c) => [c, games.filter((i) => i.source === 'emulator' && i.console === c)]),
    ] as [string, Item[]][]).map(([name, list]) => ({ name, count: list.length, children: cards(list) })),
  ]
  return (
    <main className="home">
      <Featured item={shown} items={items} actions={actions} onWheel={(e) => rows.current?.scrollBy({ top: e.deltaY, behavior: 'smooth' })} />
      <div className="shelves" data-scroll ref={rows}>
      {shelves.map(({ name, hint, wide, strip, row, count, children }, n) => count > 0 && (
        <section key={n} aria-label={name}>
          <h2>{name} <small>{hint ?? count}</small></h2>
          <div className={strip ? 'shelf strip' : row ? 'shelf strip covers' : wide ? 'shelf wide' : 'shelf'} data-nav>{children}</div>
        </section>
      ))}
      </div>
    </main>
  )
}
