// Focus navigation: keyboard, remote control (which sends keys) and gamepad.
// Uses the real DOM focus, so screen readers and the mouse keep working.

import { glideTo, releaseScroll } from './motion.ts'

export type Direction = 'up' | 'down' | 'left' | 'right'

export interface Actions {
  /** Back: closes whatever is open or exits full screen. */
  back: () => void
  /** Changes section: -1 previous, 1 next. */
  section: (step: 1 | -1) => void
  toggleFullscreen: () => void
  /** Hides the focused item. */
  hide: () => void
  /** Opens the focused item's options menu. */
  menu: () => void
  /** Opens the focused item's page. */
  details: () => void
  favorite: () => void
  /** Any game. */
  random: () => void
  palette: () => void
  /** Goes to the search, with the on-screen keyboard. */
  search: () => void
  /** Opens the on-screen keyboard for a text field. */
  type: (field: HTMLInputElement) => void
}

const FOCUSABLE = 'button:not(:disabled):not([tabindex="-1"]), input:not(:disabled):not([tabindex="-1"]), textarea, [data-card]'
const TEXT = 'input:not([type=checkbox], [type=color], [type=range])'

/** The arrow still has text to move through. Only at the end does it move to the neighboring control. */
export function keepsCaret(
  field: Pick<HTMLInputElement, 'value' | 'selectionStart' | 'selectionEnd'>,
  dir: Direction,
  lines = false,
): boolean {
  const { value, selectionStart: start, selectionEnd: end } = field
  // Date and number do not report the cursor: left and right stay with Windows.
  if (start === null || end === null) return dir === 'left' || dir === 'right'
  if (!lines && (dir === 'up' || dir === 'down')) return false
  if (start !== end) return true
  return dir === 'left' || dir === 'up' ? start > 0 : end < value.length
}

/** The modal dialog in front. */
export const topDialog = () => [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')].at(-1)

interface Group {
  root: Element
  items: HTMLElement[]
}

/** Navigation groups in screen order. With a modal dialog open, only it counts. */
function groups(): Group[] {
  const modal = topDialog()
  const roots = modal ? [modal] : [...document.querySelectorAll('[data-nav]')]
  return roots
    .map((root) => ({ root, items: [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.checkVisibility({ visibilityProperty: true })) }))
    .filter((g) => g.items.length > 0)
}

/** Side by side on screen, like the list and the panel in Focus view. */
function beside(a: Element, b: Element): boolean {
  const [m, n] = [a.getBoundingClientRect(), b.getBoundingClientRect()]
  return (m.right <= n.left + 1 || n.right <= m.left + 1) && m.top < n.bottom && n.top < m.bottom
}

/** Where to enter a group: at the active item, the nearest on the shelf or the first. */
function entry(group: Group | undefined, from: HTMLElement, dir: Direction): HTMLElement | undefined {
  if (!group) return undefined
  const active = group.items.find((el) => el.matches('.on:not(.tv-fav)'))
  if (active || !group.root.matches('.shelf')) return active ?? group.items[0]
  // Going down, enters at the first row; going up, at the last.
  const a = center(from)
  const far = (el: HTMLElement) => {
    const b = center(el)
    return (dir === 'up' ? -b.y : b.y) * 1000 + Math.abs(b.x - a.x)
  }
  return group.items.reduce((m, el) => (far(el) < far(m) ? el : m))
}

const center = (el: Element) => {
  const r = el.getBoundingClientRect()
  return { x: r.x + r.width / 2, y: r.y + r.height / 2, h: r.height }
}

/** Nearest neighbor in the direction, within the same group. */
function neighbor(from: HTMLElement, group: HTMLElement[], dir: Direction): HTMLElement | undefined {
  const a = center(from)
  const sign = dir === 'down' || dir === 'right' ? 1 : -1
  const vertical = dir === 'up' || dir === 'down'
  let best: HTMLElement | undefined
  let bestScore = Infinity
  for (const el of group) {
    if (el === from) continue
    const b = center(el)
    const dx = b.x - a.x
    const dy = b.y - a.y
    const otherRow = Math.abs(dy) > Math.min(a.h, b.h) / 2
    if (vertical !== otherRow) continue
    if ((vertical ? dy : dx) * sign <= 0) continue
    // The nearest row always wins; within it, the nearest column.
    const score = vertical ? Math.abs(dy) * 1000 + Math.abs(dx) : Math.abs(dx)
    if (score < bestScore) {
      bestScore = score
      best = el
    }
  }
  return best
}

const focus = (el: HTMLElement | undefined) => {
  choose(el)
  if (!el) return
  glideTo(el)
  // Arrives in the search with the cursor at the end: one more right arrow already leaves it.
  if (el.matches('.search')) (el as HTMLInputElement).setSelectionRange(-1, -1)
}

/** How long the arrows or the controller stay on a menu item until it is chosen. Holding the arrow passes through. */
const CHOOSE_DELAY = 150
let choosing: number | undefined

/** In menus marked with `data-choose`, stopping on an item already opens it. The focus stays where it is. */
function choose(el: HTMLElement | undefined) {
  clearTimeout(choosing)
  if (!el?.matches('[data-choose]:not(.on)')) return
  choosing = window.setTimeout(() => {
    if (document.activeElement === el && !el.matches('.on')) el.click()
  }, CHOOSE_DELAY)
}

/** Where the controller starts: the apps and sections on the home screen, otherwise the play button or the first game. */
const firstCard = () =>
  document.querySelector<HTMLElement>('.shelf.strip .tile') ??
  document.querySelector<HTMLElement>('[data-start]') ??
  document.querySelector<HTMLElement>('[data-card]') ??
  undefined

export function focusFirstCard() {
  focus(firstCard())
}

export function move(dir: Direction) {
  parkMouse()
  const all = groups()
  const from = document.activeElement as HTMLElement | null
  const index = all.findIndex((g) => from && g.items.includes(from))
  if (!from || index < 0) {
    // Nothing focused yet: starts with the games.
    // Without games on screen (Stats, empty search), goes to the top bar.
    const bar = all.find((g) => g.root.matches('.topbar')) ?? all[0]
    focus(topDialog() ? all[0]?.items[0] : (firstCard() ?? bar?.items.find((el) => el.matches('.on')) ?? bar?.items[0]))
    return
  }
  // From the search, down goes straight to the results.
  if (dir === 'down' && from.matches('.search') && firstCard()) return focusFirstCard()
  // Back is stuck to the top: it is only in the way when there is nothing else in that direction.
  const { items: near } = all[index]
  const next = neighbor(from, near.filter((el) => !el.matches('.page-back *, .head *')), dir) ?? neighbor(from, near, dir)
  if (next) {
    focus(next)
    return
  }
  const { root } = all[index]
  if (dir === 'left' || dir === 'right') {
    // A bar that wrapped onto two lines continues on the other.
    if (root.matches('.topbar, .bar')) {
      const { items } = all[index]
      return focus(items[items.indexOf(from) + (dir === 'right' ? 1 : -1)])
    }
    const left = (el: Element) => el.getBoundingClientRect().left
    const side = all.find((g) => beside(g.root, root) && left(g.root) > left(root) === (dir === 'right'))
    focus(entry(side, from, dir))
    return
  }
  const rest = dir === 'down' ? all.slice(index + 1) : all.slice(0, index).reverse()
  focus(entry(rest.find((g) => !beside(g.root, root)), from, dir))
}

/** Activates the focused element. On cards, the main button is "Play". */
export function activate() {
  const el = document.activeElement as HTMLElement | null
  if (!el || el === document.body) return move('down')
  if (el.matches('[data-card]')) el.querySelector<HTMLElement>('.play')?.click()
  else el.click()
}

/** How long the pointer stays on an item until it is selected. */
const HOVER_DELAY = 70
/** More than this in that time is just passing by, on the way elsewhere. */
const HOVER_PASSING = 60
/** A mouse tremor does not count as use. */
const TREMOR = 8
/** After typing, the mouse waits before taking the cursor from the search. */
const TYPING_PAUSE = 1500

type Point = [x: number, y: number]
const apart = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1])

/** The mouse's last real position on screen, and the one from when it was last used. */
let mouse: Point | undefined
let anchor: Point | undefined
/** The mouse is in use: the selection follows the pointer. */
let mousing = false
let typed = -Infinity
let hovering: { el: HTMLElement; timer: number } | undefined

function cancelHover() {
  clearTimeout(hovering?.timer)
  hovering = undefined
}

/** The selection moves to the arrows or controller, until the mouse moves again. */
function parkMouse() {
  cancelHover()
  mousing = false
  anchor = mouse
  document.documentElement.classList.add('parked')
}

/** The navigation item under the pointer. Text fields only get focus with a click. */
function hoverTarget(x: number, y: number): HTMLElement | undefined {
  const el = document.elementFromPoint(x, y)?.closest<HTMLElement>(FOCUSABLE)
  if (!el || el.matches(`${TEXT}, textarea`)) return undefined
  return (topDialog() ?? el.closest('[data-nav]'))?.contains(el) ? el : undefined
}

/** Someone who is typing does not lose the cursor by bumping the mouse. */
function writing(): boolean {
  const el = document.activeElement
  if (!el?.matches(`${TEXT}, textarea`)) return false
  return !el.matches('.search') || performance.now() - typed < TYPING_PAUSE
}

function hover(x: number, y: number) {
  const el = hoverTarget(x, y)
  if (el && el === hovering?.el) return
  cancelHover()
  if (!el || !document.hasFocus()) return
  if (el === document.activeElement && document.documentElement.matches('.keys')) return
  const wait = (from: Point) => window.setTimeout(() => {
    if (mouse && apart(from, mouse) > HOVER_PASSING) {
      hovering = { el, timer: wait(mouse) }
      return
    }
    hovering = undefined
    if (el.isConnected && !writing()) glideTo(el, false)
  }, HOVER_DELAY)
  hovering = { el, timer: wait(mouse ?? [x, y]) }
}

const ARROWS: Record<string, Direction> = {
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
}

export type InputKind = 'mouse' | 'keys' | 'xbox' | 'playstation'
let kind: InputKind = 'mouse'
const kindListeners = new Set<() => void>()

/** What is being used now, so hints show the right button. */
export const inputKind = () => kind
export function onInputKind(listener: () => void): () => void {
  kindListeners.add(listener)
  return () => void kindListeners.delete(listener)
}
function using(now: InputKind) {
  if (now === kind) return
  kind = now
  document.documentElement.dataset.input = now
  kindListeners.forEach((listener) => listener())
}

/** 054c is Sony. The other controllers follow the Xbox names. */
export const padKind = (id: string): InputKind => (/054c|dualsense|dualshock|playstation/i.test(id) ? 'playstation' : 'xbox')

let touched = 0
/** When the person last used the launcher, by any means. */
export const lastInput = () => touched

let wake: (() => void) | undefined
/** With the screen saver showing, the first touch only closes it. */
export function sleepUntilInput(onWake: () => void): () => void {
  wake = onWake
  return () => {
    wake = undefined
  }
}

/** Records the use. Returns whether it only served to wake the screen. */
function touch(): boolean {
  touched = performance.now()
  if (!wake) return false
  wake()
  wake = undefined
  return true
}

function onKey(e: KeyboardEvent, actions: Actions) {
  if (!['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) using('keys')
  if (touch()) return e.preventDefault()
  if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
    e.preventDefault()
    if (!e.repeat) actions.palette()
    return
  }
  if (e.altKey && !e.ctrlKey && !e.shiftKey && e.key === 'ArrowLeft') {
    e.preventDefault()
    if (!e.repeat) actions.back()
    return
  }
  if (e.ctrlKey || e.altKey || e.metaKey) return
  const target = e.target as HTMLElement
  typed = performance.now()
  const lines = target.matches('textarea')
  const typing = lines || target.matches(TEXT)
  const modal = topDialog() !== undefined
  const dir = ARROWS[e.key]
  const handled = (() => {
    if (dir) {
      if (typing) {
        const field = target as HTMLInputElement
        if (e.shiftKey || keepsCaret(field, dir, lines)) return false
        // Holding the arrow to move through the text stops at the end, instead of leaving by accident.
        if (e.repeat && field.value) return true
      }
      move(dir)
      return true
    }
    switch (e.key) {
      case 'Enter':
        if (e.repeat) return true
        if (target.matches('[data-card]')) {
          activate()
          return true
        }
        if (typing && !lines && !modal) {
          const field = target as HTMLInputElement
          // On a TV, the remote control sends Enter and has no letters.
          if (!field.value && document.documentElement.matches('.tv')) actions.type(field)
          else focusFirstCard()
          return true
        }
        return false // buttons and forms already handle Enter
      case 'F11':
        if (!e.repeat) actions.toggleFullscreen()
        return true
      case 'Escape':
        if (modal) return false // the modal dialog itself closes with Esc
        actions.back()
        return true
      case 'Backspace':
        if (typing) return false
        if (!e.repeat) actions.back()
        return true
      case 'BrowserBack':
      case 'GoBack':
        actions.back()
        return true
      case 'PageUp':
      case 'ChannelUp':
        if (!modal) actions.section(-1)
        return true
      case 'PageDown':
      case 'ChannelDown':
        if (!modal) actions.section(1)
        return true
      case 'Delete':
        if (!target.matches('[data-card]') || e.repeat) return false
        actions.hide()
        return true
      case 'i':
      case 'I':
        if (typing || modal || e.repeat) return false
        actions.details()
        return true
      case 'f':
      case 'F':
        if (typing || modal || e.repeat) return false
        actions.favorite()
        return true
      case 'r':
      case 'R':
        if (typing || modal || e.repeat) return false
        actions.random()
        return true
      case '/':
        if (typing || modal) return false
        document.querySelector<HTMLInputElement>('.search')?.focus()
        return true
      default:
        return false
    }
  })()
  if (handled) e.preventDefault()
}

// Standard Gamepad API mapping (Xbox / DualSense).
const BUTTON = { a: 0, b: 1, x: 2, y: 3, lb: 4, rb: 5, view: 8, start: 9, stick: 10, up: 12, down: 13, left: 14, right: 15 }
const DEAD_ZONE = 0.5
const REPEAT_DELAY = 400
const REPEAT_EVERY = 120

/** A button: in a text field, opens the on-screen keyboard. */
function pressA(actions: Actions) {
  const el = document.activeElement
  if (el instanceof HTMLInputElement && el.matches(TEXT)) actions.type(el)
  else activate()
}

export type PadInput = Direction | 'a' | 'b' | 'x' | 'y' | 'lb' | 'rb' | 'view' | 'start' | 'stick'
let grabbed: ((input: PadInput) => boolean) | undefined
/** A full-screen screen, like the TV player, takes the controller: returning true means it handled the input. */
export function grabPad(handler?: (input: PadInput) => boolean) {
  grabbed = handler
}
const taken = (input: PadInput) => grabbed?.(input) === true

/** Reads one controller frame. Separate from the loop so it can be tested. */
export function createPadReader(actions: Actions, go = move, press = () => pressA(actions)) {
  // Starts as "everything pressed": whoever was already holding a button must release it first.
  let before: Set<number> | null = null
  let held: Direction | null = null
  let nextRepeat = 0

  return {
    reset() {
      before = null
      held = null
    },
    read(pad: Pick<Gamepad, 'buttons' | 'axes'>, now: number) {
      const down = new Set<number>()
      pad.buttons.forEach((b, i) => b.pressed && down.add(i))
      const [x = 0, y = 0] = pad.axes
      const stick: Direction | null =
        Math.max(Math.abs(x), Math.abs(y)) < DEAD_ZONE
          ? null
          : Math.abs(x) > Math.abs(y)
            ? x > 0 ? 'right' : 'left'
            : y > 0 ? 'down' : 'up'
      const dir: Direction | null = down.has(BUTTON.up) ? 'up'
        : down.has(BUTTON.down) ? 'down'
        : down.has(BUTTON.left) ? 'left'
        : down.has(BUTTON.right) ? 'right'
        : stick

      if (before === null) {
        before = down
        held = dir
        nextRepeat = now + REPEAT_DELAY
        return
      }
      const previous = before
      const active = dir !== null || [...down].some((b) => !previous.has(b))
      if (active && touch()) {
        before = down
        held = dir
        nextRepeat = now + REPEAT_DELAY
        return
      }
      before = down
      const pressed = (b: number) => down.has(b) && !previous.has(b)

      if (dir !== held) {
        held = dir
        nextRepeat = now + REPEAT_DELAY
        if (dir && !taken(dir)) go(dir)
      } else if (dir && now >= nextRepeat) {
        nextRepeat = now + REPEAT_EVERY
        if (!taken(dir)) go(dir)
      }
      if (pressed(BUTTON.a) && !taken('a')) press()
      if (pressed(BUTTON.b) && !taken('b')) actions.back()
      if (pressed(BUTTON.x) && !taken('x')) actions.menu()
      if (pressed(BUTTON.y) && !taken('y')) actions.details()
      if (pressed(BUTTON.view) && !taken('view')) actions.search()
      if (pressed(BUTTON.lb) && !taken('lb')) actions.section(-1)
      if (pressed(BUTTON.rb) && !taken('rb')) actions.section(1)
      if (pressed(BUTTON.stick) && !taken('stick')) actions.random()
      if (pressed(BUTTON.start) && !taken('start')) actions.toggleFullscreen()
    },
  }
}

/** The mouse's "back" side button. */
const SIDE_BACK = 3

/** Connects keyboard and controller. Returns the function that disconnects. */
export function startNavigation(actions: Actions): () => void {
  const keydown = (e: KeyboardEvent) => onKey(e, actions)
  const pointer = () => document.documentElement.classList.remove('keys')
  const moved = (e: PointerEvent) => {
    // When the page scrolls or a dialog opens, the browser reports it without the mouse having moved.
    const at: Point = [e.screenX, e.screenY]
    if (mouse && apart(at, mouse) === 0) return
    mouse = at
    anchor ??= at
    if (apart(at, anchor) > TREMOR) {
      anchor = at
      if (touch()) return
      mousing = e.pointerType === 'mouse'
      using('mouse')
      document.documentElement.classList.remove('parked')
    }
    if (!mousing) return
    // With the button pressed, it is a drag.
    if (e.buttons) cancelHover()
    else hover(e.clientX, e.clientY)
  }
  const pressedAnywhere = (e: PointerEvent) => {
    const woke = touch()
    const back = e.button === SIDE_BACK
    if (!woke && !back) return
    e.preventDefault()
    e.stopPropagation()
    if (back && !woke) actions.back()
  }
  // The side buttons do not touch the browser history.
  const released = (e: MouseEvent) => {
    if (e.button >= SIDE_BACK) e.preventDefault()
  }
  touched = performance.now()
  window.addEventListener('pointermove', moved)
  window.addEventListener('pointerdown', pressedAnywhere, true)
  window.addEventListener('mouseup', released)
  window.addEventListener('wheel', touch, { passive: true })
  window.addEventListener('wheel', cancelHover, { passive: true })
  window.addEventListener('pointerdown', cancelHover)
  document.documentElement.addEventListener('pointerleave', cancelHover)
  window.addEventListener('focus', touch)
  window.addEventListener('keydown', keydown)
  window.addEventListener('pointerdown', pointer)
  window.addEventListener('pointerdown', releaseScroll)
  window.addEventListener('wheel', releaseScroll, { passive: true })

  const readers = new Map<number, ReturnType<typeof createPadReader>>()
  let frame = 0
  const loop = (now: number) => {
    frame = requestAnimationFrame(loop)
    // With a game in front, the controller belongs to the game.
    if (!document.hasFocus()) {
      readers.forEach((r) => r.reset())
      return
    }
    for (const pad of navigator.getGamepads()) {
      if (!pad?.connected) continue
      let reader = readers.get(pad.index)
      if (!reader) readers.set(pad.index, (reader = createPadReader(actions)))
      if (pad.buttons.some((b) => b.pressed) || pad.axes.slice(0, 2).some((a) => Math.abs(a) > DEAD_ZONE)) using(padKind(pad.id))
      reader.read(pad, now)
    }
  }
  frame = requestAnimationFrame(loop)

  return () => {
    window.removeEventListener('pointermove', moved)
    window.removeEventListener('pointerdown', pressedAnywhere, true)
    window.removeEventListener('mouseup', released)
    window.removeEventListener('wheel', touch)
    window.removeEventListener('wheel', cancelHover)
    window.removeEventListener('pointerdown', cancelHover)
    document.documentElement.removeEventListener('pointerleave', cancelHover)
    cancelHover()
    window.removeEventListener('focus', touch)
    window.removeEventListener('keydown', keydown)
    window.removeEventListener('pointerdown', pointer)
    window.removeEventListener('pointerdown', releaseScroll)
    window.removeEventListener('wheel', releaseScroll)
    cancelAnimationFrame(frame)
  }
}
