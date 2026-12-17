import { useEffect, useRef, useState } from 'react'
import { fileUrl, getShowcase, type Slide } from './api'
import type { Item } from './data'
import { locale, t } from './i18n'
import { lastInput, sleepUntilInput } from './nav'

const POOL = 60
const IMAGE = 12_000
const VIDEO = 30_000

const shuffle = <T,>(list: T[]) => {
  const all = [...list]
  for (let n = all.length - 1; n > 0; n--) {
    const other = Math.floor(Math.random() * (n + 1))
    ;[all[n], all[other]] = [all[other], all[n]]
  }
  return all
}

/** Stored art and trailers, in full screen. Any key, touch or movement closes it. */
function Show({ slides, trailers, onWake }: { slides: Slide[]; trailers: boolean; onWake: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [at, setAt] = useState(0)
  const [time, setTime] = useState('')
  const [back] = useState(() => document.activeElement as HTMLElement | null)
  const slide = slides[at % slides.length]
  const video = trailers && slide.trailer
  useEffect(() => {
    dialog.current?.showModal()
    const stop = sleepUntilInput(onWake)
    return () => {
      stop()
      back?.focus({ preventScroll: true })
    }
  }, [onWake, back])
  useEffect(() => {
    setTime(new Date().toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' }))
    const timer = setTimeout(() => setAt((n) => n + 1), video ? VIDEO : IMAGE)
    return () => clearTimeout(timer)
  }, [at, video])
  return (
    <dialog ref={dialog} className="saver" aria-label={t('Screen saver')} onClose={onWake}>
      <div key={at}>
        <img className="saver-art" src={fileUrl(slide.hero)} alt="" />
        {video && <video className="saver-art" src={fileUrl(video)} muted autoPlay playsInline onEnded={() => setAt((n) => n + 1)} onError={() => setAt((n) => n + 1)} />}
        <div className="saver-name">{slide.logo ? <img src={fileUrl(slide.logo)} alt={slide.name} /> : slide.name}</div>
      </div>
      <time>{time}</time>
    </dialog>
  )
}

/** Waits for the person to be idle. Never starts with a game open or the window in the background. */
export default function Saver({ minutes, trailers, items }: { minutes: number; trailers: boolean; items: Item[] }) {
  const [slides, setSlides] = useState<Slide[]>([])
  const now = useRef(items)
  useEffect(() => {
    now.current = items
  })
  useEffect(() => {
    if (!minutes) return
    let live = true
    const check = async () => {
      const games = now.current.filter((i) => i.kind !== 'app' && i.kind !== 'site')
      const resting = () => performance.now() - lastInput() > minutes * 60_000 && document.hasFocus() && !now.current.some((i) => i.running) && !document.documentElement.classList.contains('watching')
      if (!resting()) return
      const found = await getShowcase(shuffle(games).slice(0, POOL)).catch(() => [])
      if (live && found.length > 0 && resting()) setSlides((old) => (old.length > 0 ? old : found))
    }
    const timer = setInterval(check, 5000)
    return () => {
      live = false
      clearInterval(timer)
    }
  }, [minutes])
  const [wake] = useState(() => () => setSlides([]))
  // A game that opened while the screen saver was showing.
  if (slides.length === 0 || items.some((i) => i.running)) return null
  return <Show slides={slides} trailers={trailers} onWake={wake} />
}
