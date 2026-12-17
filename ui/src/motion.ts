// Navigation motion: scrolling and the selection outline follow the same spring,
// so they move together. A new step continues from the current position and speed.

/** Spring stiffness: reaches 95% in about 200 ms, without overshooting. */
const STIFFNESS = 24
const DONE = 0.4
/** After a stutter, the spring does not jump to compensate. */
const MAX_STEP = 1 / 30
const MARGIN = 24

export interface Spring {
  /** Distance to the destination. */
  d: number
  v: number
}

/** One step of the critically damped spring. Gives the same path at 60 or 164 Hz. */
export function step({ d, v }: Spring, dt: number): Spring {
  const j = v + STIFFNESS * d
  const decay = Math.exp(-STIFFNESS * dt)
  return { d: (d + j * dt) * decay, v: (v - STIFFNESS * j * dt) * decay }
}

const resting = ({ d, v }: Spring) => Math.abs(d) < DONE && Math.abs(v) < DONE * STIFFNESS

/** How much to scroll for the item's range to fit the visible area, with margin, or to stay in the middle. */
export function distance(item: [number, number], area: [number, number], margin: number, center: boolean): number {
  const size = item[1] - item[0]
  const room = area[1] - area[0]
  if (center) return (item[0] + item[1] - area[0] - area[1]) / 2
  const gap = Math.max(0, Math.min(margin, (room - size) / 2))
  if (item[0] < area[0] + gap) return item[0] - area[0] - gap
  if (item[1] > area[1] - gap) return Math.min(item[1] - area[1] + gap, item[0] - area[0] - gap)
  return 0
}

interface Scroller {
  box: Element
  axis: 'x' | 'y'
  /** Fraction of a pixel that the browser's scrolling rounds. */
  rest: number
  v: number
}

const root = () => document.documentElement
const animated = () => !root().matches('.motion-reduced, .motion-off') && !document.hidden

/** What holds the Back button at the top of a dialog. */
const PINNED = '.page-back, .settings > .head'

/** Everything that must scroll to show the element, from inside out. */
function scrollers(el: Element): Scroller[] {
  const found: Scroller[] = []
  const page = document.scrollingElement ?? root()
  // The top bar is sticky, but reaching it means going back to the start of the page.
  if (el.closest('.topbar')) found.push({ box: page, axis: 'y', rest: 0, v: 0 })
  // Back is sticky too: reaching it with the arrows means going back to the start of the dialog.
  const pinned = el.closest(PINNED)?.parentElement
  if (pinned) found.push({ box: pinned, axis: 'y', rest: 0, v: 0 })
  for (let box = el.parentElement; box && box !== document.body; box = box.parentElement) {
    const style = getComputedStyle(box)
    const rolls = (overflow: string) => overflow === 'auto' || overflow === 'scroll'
    if (rolls(style.overflowX) && box.scrollWidth > box.clientWidth) found.push({ box, axis: 'x', rest: 0, v: 0 })
    if (rolls(style.overflowY) && box.scrollHeight > box.clientHeight) found.push({ box, axis: 'y', rest: 0, v: 0 })
    // What is fixed to the screen does not depend on the page's scrolling.
    if (box.matches('dialog') || style.position === 'fixed' || style.position === 'sticky') return found
  }
  if (page.scrollHeight > page.clientHeight) found.push({ box: page, axis: 'y', rest: 0, v: 0 })
  return found
}

/** Screen area where the content appears, without the fixed bars. */
function visible(box: Element, axis: 'x' | 'y'): [number, number] {
  if (box === (document.scrollingElement ?? root())) {
    const top = document.querySelector('.topbar')?.getBoundingClientRect().bottom ?? 0
    return [Math.max(0, top), document.querySelector('.hints')?.getBoundingClientRect().top ?? window.innerHeight]
  }
  const r = box.getBoundingClientRect()
  // The title stuck to the top of the dialog covers what passes underneath.
  const head = box.querySelector(':scope > .head')?.getBoundingClientRect().bottom ?? r.top
  // A ruler or column stuck to the box's edge is declared with scroll-padding.
  const { scrollPaddingTop, scrollPaddingLeft } = getComputedStyle(box)
  const stuck = (size: string) => parseFloat(size) || 0
  return axis === 'x' ? [r.left + stuck(scrollPaddingLeft), r.right] : [Math.max(r.top + stuck(scrollPaddingTop), head), r.bottom]
}

/** How much is left to scroll now. Measured on every frame: the screen may change midway. */
function remaining(el: Element, { box, axis }: Scroller): number {
  const x = axis === 'x'
  const at = x ? box.scrollLeft : box.scrollTop
  const max = x ? box.scrollWidth - box.clientWidth : box.scrollHeight - box.clientHeight
  // In the top featured area, shows the whole art, not just the button.
  if (!x && box === document.scrollingElement && el.closest('.topbar')) return -at
  if (!x && el.closest(PINNED)) return -at
  if (!x && el.closest('[data-top]') && (box.matches('[data-scroll]') || box === document.scrollingElement)) return -at
  // On Home, the row sits at the top of the area; the first one brings the shelf's title along.
  const shelf = x ? null : el.closest('.shelves > section')
  if (shelf) {
    const top = el.getBoundingClientRect().top
    const first = shelf.querySelector('[data-card]')?.getBoundingClientRect().top ?? top
    const want = top - first < 1 ? shelf.getBoundingClientRect().top : top - MARGIN / 2
    return Math.max(-at, Math.min(max - at, want - visible(box, axis)[0]))
  }
  // Stuck to the side, it is always in view.
  if (x && getComputedStyle(el).position === 'sticky') return 0
  const r = el.getBoundingClientRect()
  const card = el.matches('[data-card]')
  const want = distance(x ? [r.left, r.right] : [r.top, r.bottom], visible(box, axis), MARGIN, card && !x)
  return Math.max(-at, Math.min(max - at, want))
}

function scrollBy({ box, axis }: Scroller, by: number) {
  if (axis === 'x') box.scrollLeft += by
  else box.scrollTop += by
}

interface Box {
  x: number
  y: number
  w: number
  h: number
  /** Corner radius. */
  r: number
}
const SIDES = ['x', 'y', 'w', 'h', 'r'] as const

/** Where the element's focus outline sits, with the CSS thickness and offset. */
function outline(el: Element) {
  const shown = el.querySelector(':scope.card > .cover') ?? el
  const style = getComputedStyle(shown)
  const width = parseFloat(style.outlineWidth) || 0
  const grow = width + (parseFloat(style.outlineOffset) || 0)
  const radius = style.borderTopLeftRadius
  const measure = (): Box => {
    const r = shown.getBoundingClientRect()
    const corner = radius.endsWith('%') ? (r.width * parseFloat(radius)) / 100 : parseFloat(radius)
    return { x: r.x - grow, y: r.y - grow, w: r.width + 2 * grow, h: r.height + 2 * grow, r: Math.max(0, Math.min(corner, r.height / 2) + grow) }
  }
  return { measure, width, color: style.outlineColor }
}

interface Flight {
  el: HTMLElement
  rolls: Scroller[]
  ring?: { measure: () => Box; offset: Record<keyof Box, Spring> }
}

let flight: Flight | undefined
let frame = 0
let last = 0
/** The outline's last place, to leave from it even if the item vanished from the screen. */
let place: Box | undefined
let ringElement: HTMLElement | undefined

/** The outline that flies. It is a popover so it stays above modal dialogs. */
function ring(): HTMLElement {
  if (!ringElement) {
    ringElement = document.createElement('div')
    ringElement.className = 'focus-ring'
    ringElement.popover = 'manual'
    ringElement.ariaHidden = 'true'
    document.body.append(ringElement)
  }
  return ringElement
}

function finish() {
  cancelAnimationFrame(frame)
  // At the destination, the element's own normal outline is what appears.
  flight?.el.removeAttribute('data-gliding')
  if (ringElement?.matches(':popover-open')) ringElement.hidePopover()
  flight = undefined
}

function draw(now: number) {
  if (!flight) return
  const { el, rolls } = flight
  if (!el.isConnected || (flight.ring && document.activeElement !== el)) return finish()
  const dt = Math.min(MAX_STEP, Math.max(0.001, (now - last) / 1000))
  last = now
  let moving = false
  let [restX, restY] = [0, 0]
  for (const s of rolls) {
    const left = remaining(el, s) - s.rest
    const next = step({ d: -left, v: s.v }, dt)
    if (resting(next)) {
      scrollBy(s, Math.round(left + s.rest))
      s.rest = s.v = 0
      continue
    }
    moving = true
    const by = left + next.d + s.rest
    const whole = Math.round(by)
    if (whole) scrollBy(s, whole)
    s.rest = by - whole
    s.v = next.v
    if (s.axis === 'x') restX += s.rest
    else restY += s.rest
  }
  if (flight.ring) {
    const { offset, measure } = flight.ring
    const to = measure()
    for (const side of SIDES) {
      offset[side] = step(offset[side], dt)
      if (!resting(offset[side])) moving = true
      to[side] += offset[side].d
    }
    to.x -= restX
    to.y -= restY
    place = to
    const { style } = ring()
    style.transform = `translate(${to.x}px, ${to.y}px)`
    // Between equal items the size does not change, and only the position is animated.
    style.width = `${to.w.toFixed(1)}px`
    style.height = `${to.h.toFixed(1)}px`
    style.borderRadius = `${to.r.toFixed(1)}px`
  }
  if (moving) frame = requestAnimationFrame(draw)
  else finish()
}

function start(next: Flight) {
  // What was already scrolling keeps its speed.
  for (const s of next.rolls) {
    const before = flight?.rolls.find((o) => o.box === s.box && o.axis === s.axis)
    if (before) Object.assign(s, { v: before.v, rest: before.rest })
  }
  const flying = flight !== undefined
  if (flight && flight.el !== next.el) flight.el.removeAttribute('data-gliding')
  flight = next
  cancelAnimationFrame(frame)
  if (!flying) last = performance.now()
  frame = requestAnimationFrame(draw)
}

const jump = (el: Element) => scrollers(el).forEach((s) => scrollBy(s, remaining(el, s)))

/** Scrolls until the element appears. */
export function reveal(el: HTMLElement) {
  if (!animated()) return jump(el)
  start({ el, rolls: scrollers(el) })
}

/** Takes the selection to the element, which gets focus right away. With the mouse, the page does not scroll. */
export function glideTo(el: HTMLElement, scroll = true) {
  const before = document.activeElement
  const visibleBefore = root().matches('.keys') && before instanceof HTMLElement && before !== document.body
  // The highlight must appear even if the mouse was used last.
  root().classList.add('keys')
  const from = flight?.ring ? place : visibleBefore && before !== el ? outline(before).measure() : place
  el.focus({ preventScroll: true })
  if (!animated()) {
    finish()
    if (scroll) jump(el)
    return
  }
  const rolls = scroll ? scrollers(el) : []
  const { measure, width, color } = outline(el)
  const to = measure()
  if (!from || before === el) {
    place = to
    return start({ el, rolls })
  }
  // From very far, the outline enters from the edge of the screen.
  const y = Math.max(-from.h, Math.min(window.innerHeight, from.y))
  const x = Math.max(-from.w, Math.min(window.innerWidth, from.x))
  const origin = { ...from, x, y }
  const speed = flight?.ring?.offset
  const offset = Object.fromEntries(SIDES.map((s) => [s, { d: origin[s] - to[s], v: speed?.[s].v ?? 0 }])) as Record<keyof Box, Spring>
  el.setAttribute('data-gliding', '')
  const line = ring()
  line.style.borderWidth = `${width}px`
  line.style.borderColor = color
  if (!line.matches(':popover-open')) {
    line.style.transform = `translate(${x}px, ${y}px)`
    line.showPopover()
  }
  start({ el, rolls, ring: { measure, offset } })
}

/** With the wheel or touch, the person controls the scrolling. */
export function releaseScroll() {
  if (flight) flight.rolls = []
}
