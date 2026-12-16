import { useEffect, useRef, useState } from 'react'
import { getTrailer } from './api'
import { topDialog } from './nav'

/** How long to stay on a game until the preview starts. */
const IDLE = 1500
/** Skips the age rating and the opening logos. */
const SKIP = 8

const allowed = () => !document.documentElement.matches('.no-trailers, .motion-reduced, .motion-off, .contrast')

/** Silent trailer over the art. Stops when the window or page leaves the front. */
export default function Trailer({ id, available }: { id: string; available?: boolean }) {
  const video = useRef<HTMLVideoElement>(null)
  const [src, setSrc] = useState<string>()
  const [playing, setPlaying] = useState(false)
  useEffect(() => {
    if (!available || !allowed()) return
    let live = true
    const timer = setTimeout(() => {
      if (document.hasFocus()) getTrailer(id).then((url) => live && url && setSrc(url), () => {})
    }, IDLE)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [id, available])
  useEffect(() => {
    if (!src) return
    const check = () => {
      const el = video.current
      if (!el) return
      const front = (el.closest('dialog') ?? undefined) === topDialog()
      if (front && document.hasFocus() && allowed()) el.play().catch(() => {})
      else el.pause()
    }
    check()
    const timer = setInterval(check, 500)
    return () => clearInterval(timer)
  }, [src])
  if (!src) return null
  return <video ref={video} className={playing ? 'hero trailer on' : 'hero trailer'} src={src} muted loop playsInline aria-hidden="true" tabIndex={-1} onLoadedMetadata={(e) => {
    const el = e.currentTarget
    if (el.duration > SKIP * 3) el.currentTime = SKIP
  }} onPlaying={() => setPlaying(true)} onError={() => setSrc(undefined)} />
}
