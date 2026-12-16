import { useEffect, useRef, useState } from 'react'
import { fetchDetails, fetchMedia, getDetails, getExtras, type Details, type Extras } from './api'
import type { Item } from './data'

const known = new Map<string, Details>()
export const knownExtras = new Map<string, Extras>()
/** Images already tried since the app opened. */
const tried = new Set<string>()

const keyOf = (item: Item) => `${item.id}|${item.name}|${item.cover}`

/** Decoded images of the latest games, so the swap does not show an empty frame. */
const images: HTMLImageElement[] = []
const IMAGES = 12

async function decode(src: string | null) {
  if (!src || images.some((i) => i.src === src)) return
  const image = new Image()
  image.src = src
  images.push(image)
  if (images.length > IMAGES) images.shift()
  // A broken image does not stop the swap; the screen shows the name instead.
  await image.decode().catch(() => {})
}

/** Gets a game ready to appear at once: texts and images already on the PC. */
async function prime(item: Item) {
  const key = keyOf(item)
  const details = known.get(key) ?? (await getDetails(item.id))
  if (!known.has(key)) known.set(key, details)
  await Promise.all([
    decode(details.hero ?? details.backdrop),
    decode(details.logo),
    knownExtras.has(item.id) ? undefined : getExtras(item.id).then((e) => knownExtras.set(item.id, e)),
  ])
}

/** A game's large art, if it is already on the PC. */
export async function heroOf(item: Item): Promise<string | undefined> {
  await prime(item).catch(() => {})
  const details = known.get(keyOf(item))
  return details?.hero ?? details?.backdrop ?? undefined
}

/** With the d-pad held, only changes when the selection stops. */
const SETTLE = 60
const PATIENCE = 800

/**
 * The game that can appear now: remains the previous one until the new one is ready.
 * `near` are the neighbors, prepared before anyone reaches them.
 */
export function useReady(item: Item, near: Item[] = []): Item {
  const [shown, setShown] = useState(item)
  const ready = keyOf(shown) === keyOf(item)
  const neighbors = useRef(near)
  useEffect(() => {
    neighbors.current = near
  })
  useEffect(() => {
    let live = true
    const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))
    const run = async () => {
      if (!ready) {
        await wait(SETTLE)
        if (!live) return
        await Promise.race([prime(item).catch(() => {}), wait(PATIENCE)])
        if (live) setShown(item)
        return
      }
      for (const other of neighbors.current) {
        if (!live) return
        await prime(other).catch(() => {})
      }
    }
    run()
    return () => {
      live = false
    }
    // Only a change of game matters; favoriting, for example, does not restart the wait.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [keyOf(item), ready])
  // For the same game, the newest object counts (favorite, status…).
  return ready ? item : shown
}

/**
 * An item's details: first what is already on the PC, then what is missing from the internet.
 * `delay` avoids fetching games the focus is only passing over.
 */
export function useDetails(item: Item, delay = 0) {
  const [state, setState] = useState<{ key: string; details?: Details; loading: boolean; error: string }>()
  const { id } = item
  const key = keyOf(item)
  // A new session changes the history.
  const use = `${item.last}|${item.seconds}`

  useEffect(() => {
    let live = true
    const put = (details: Details, loading: boolean) => {
      known.set(key, details)
      if (live) setState({ key, details, loading, error: '' })
    }
    const run = async () => {
      try {
        let details = await getDetails(id)
        put(details, details.stale)
        if (live && details.stale) {
          details = await fetchDetails(id)
          put(details, details.missing_media)
        }
        if (live && details.missing_media && !tried.has(key)) {
          tried.add(key)
          details = await fetchMedia(id)
        }
        put(details, false)
      } catch (e) {
        if (live) setState({ key, details: known.get(key), loading: false, error: String(e) })
      }
    }
    const timer = setTimeout(run, delay)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [id, key, use, delay])

  return state?.key === key ? state : { details: known.get(key), loading: true, error: '' }
}
