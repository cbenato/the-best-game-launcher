import assert from 'node:assert/strict'
import test from 'node:test'
import { ago, duration, hours, size } from '../src/format.ts'
import { themeCss, themeLook, luminance, readable, readPrefs, defaultLook, variables } from '../src/prefs.ts'
import { AUTO, droppedPrograms, groupItems, joinCopies, markStarting, launchable, moveTo, orderSections, related, seriesOf } from '../src/library.ts'
import { keepsCaret } from '../src/nav.ts'
import { score, search } from '../src/search.ts'
import { recap, span, summarize } from '../src/period.ts'

test('search ignores accents and punctuation', () => {
  assert.ok(score('pokemon', 'Pokémon Diamond'))
  assert.ok(score('counterstrike', 'Counter-Strike 2'))
  assert.ok(score('cafe', 'Café'))
})

test('search tolerates small typos, but not anything', () => {
  assert.ok(score('cyberpnuk', 'Cyberpunk 2077'))
  assert.ok(score('zleda', 'The Legend of Zelda'))
  assert.ok(score('mraio kart', 'Mario Kart 8'))
  assert.equal(score('halo', 'Mario Kart 8'), 0)
  assert.equal(score('cs', 'Dota 2'), 0)
})

test('the best results come first', () => {
  const names = ['Super Mario World', 'Mario Party 2', 'Dota 2'].map((name) => ({ name }))
  assert.deepEqual(search('mario p', names).map((i) => i.name), ['Mario Party 2'])
  assert.deepEqual(search('mario', names).map((i) => i.name), ['Mario Party 2', 'Super Mario World'])
  assert.equal(search(' ', names).length, 3)
})

test('dates, durations and sizes', () => {
  const now = new Date(2026, 5, 10, 1)
  assert.equal(ago(new Date(2026, 5, 9, 23).getTime() / 1000, now), 'yesterday')
  assert.equal(ago(new Date(2026, 5, 10, 0).getTime() / 1000, now), 'today')
  assert.equal(ago(new Date(2026, 4, 1).getTime() / 1000, now), '5/1/2026')
  assert.equal(duration(20), 'less than 1 min')
  assert.equal(duration(3600), '1 h')
  assert.equal(duration(5430), '1 h 31 min')
  assert.equal(hours(0), '–')
  assert.equal(hours(600), '10 min')
  assert.equal(hours(4 * 3600 + 1000), '4½ h')
  assert.equal(hours(12 * 3600 + 500), '12 h')
  assert.equal(hours(80.6 * 3600), '81 h')
  assert.equal(size(1024 ** 3 * 2.5), '2.5 GB')
})

test('text always contrasts with the background', () => {
  const contrast = (a: string, b: string) => {
    const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m)
    return (x + 0.05) / (y + 0.05)
  }
  for (const color of ['#000000', '#ffffff', '#777777', '#3b4cff', '#f08c00', '#2f9e44']) {
    assert.ok(contrast(color, readable(color)) >= 4.5, color)
  }
  const custom = variables({ ...defaultLook, theme: 'custom', color: '#ffeedd' })
  assert.equal(custom['--text'], '#14161d')
  assert.equal(variables({ ...defaultLook, contrast: true })['--bg'], '#000000')
})

test('old or damaged preferences do not break the screen', () => {
  assert.equal(readPrefs('{').view, 'grid')
  const old = readPrefs('{"look":{"accent":"#ff0000"},"profiles":[{"name":"x","look":{}}]}')
  assert.equal(old.look.accent, '#ff0000')
  assert.equal(old.look.density, 'normal')
  assert.deepEqual(old.profiles[0].look, defaultLook)
})

test('stats by period', () => {
  const now = new Date(2026, 11, 15, 12)
  const at = (y: number, m: number, d: number, h = 20) => new Date(y, m - 1, d, h).getTime() / 1000
  const sessions = [
    { id: 1, item_id: 'a', started: at(2026, 12, 14, 0), seconds: 60 },
    { id: 2, item_id: 'b', started: at(2026, 12, 14, 23), seconds: 100 },
    { id: 3, item_id: 'a', started: at(2026, 12, 13, 23), seconds: 1000 },
    { id: 4, item_id: 'a', started: at(2025, 1, 2), seconds: 5000 },
  ]
  const week = summarize(sessions, 'week', span('week', 0, sessions, now))
  assert.equal(week.bars.length, 7)
  assert.deepEqual([week.seconds, week.days, week.bars[0].seconds], [160, 1, 160], 'Sunday belongs to the previous week')
  assert.deepEqual(week.games.map((g) => g.id), ['b', 'a'])
  assert.equal(summarize(sessions, 'week', span('week', 1, sessions, now)).seconds, 1000)
  assert.equal(summarize(sessions, 'month', span('month', 0, sessions, now)).bars.length, 31)
  assert.equal(summarize(sessions, 'year', span('year', 1, sessions, now)).bars[0].seconds, 5000)
  const all = summarize(sessions, 'all', span('all', 0, sessions, now))
  assert.deepEqual(all.bars.map((b) => [b.label, b.seconds]), [['2025', 5000], ['2026', 1160]])
})

test('copies in other stores', () => {
  const item = (id: string, more = {}) => ({ id, name: id, source: 'steam' as const, hue: 0, ...more })
  const [one, alone] = joinCopies([item('a', { missing: true, seconds: 10 }), item('b', { seconds: 5, last: 3 }), item('c')], { b: 'a', c: 'gone' })
  assert.deepEqual([one.seconds, one.last, one.missing, alone.id], [15, 3, false, 'c'])
  assert.equal(launchable(one).id, 'b', 'the main one left the PC')
  assert.equal(launchable(alone).id, 'c')
})

test('section order', () => {
  assert.deepEqual(orderSections(['home', 'all', 'steam', 'xbox', 'stats'], ['steam', 'home', 'stats', 'riot'], ['xbox']), ['steam', 'home', 'all', 'stats'])
  assert.deepEqual(orderSections(['home', 'all', 'stats'], [], ['all']), ['home', 'all', 'stats'], 'All never disappears')
  assert.deepEqual(moveTo([1, 2, 3], 3, 1), [3, 1, 2])
  assert.deepEqual(droppedPrograms(['C:\\a.EXE', 'b.txt']), ['C:\\a.EXE'])
})

test('grouping, series and similar games', () => {
  const item = (id: string, name: string, more = {}) => ({ id, name, source: 'steam' as const, hue: 0, ...more })
  assert.equal(seriesOf('Mega Man X: Legacy Collection'), 'Mega Man X'.replace(/ X$/, ''))
  assert.equal(seriesOf('Mario Party 2'), 'Mario Party')
  const items = [item('a', 'Mario Party 2', { genres: ['Party'], year: 1999 }), item('b', 'Mario Party 3', { status: 'beaten' as const }), item('c', 'Tetris', { genres: ['Party', 'Puzzle'] })]
  const labels = { source: () => 'Steam', status: { playing: 'Playing', beaten: 'Beaten' } }
  const names = (g: 'genre' | 'series' | 'status' | 'year') => groupItems(items, g, labels).map(([n, l]) => [n, l.length])
  assert.deepEqual(names('genre'), [['Party', 2], ['Puzzle', 1], ['Unknown genre', 1]])
  assert.deepEqual(names('series'), [['Mario Party', 2], ['Other games', 1]])
  assert.deepEqual(names('status'), [['Beaten', 1], ['No status', 2]])
  assert.deepEqual(related(items[0], items).map((i) => i.id), ['b'])
})

test('year in review', () => {
  const at = (m: number, d: number) => new Date(2026, m - 1, d, 20).getTime() / 1000
  const s = (id: number, started: number, seconds: number) => ({ id, item_id: 'a', started, seconds })
  const r = recap([s(1, at(3, 30), 10), s(2, at(3, 31), 50), s(3, at(4, 1), 20), s(4, at(6, 1), 5)], 2026)
  assert.deepEqual([r.streak, r.month?.name, r.longest?.id, r.seconds], [3, 'March', 2, 85])
  assert.equal(recap([], 2026).month, undefined)
})

test('the arrow only leaves the text field when the cursor is at the end', () => {
  const field = (value: string, start: number | null, end = start) => ({ value, selectionStart: start, selectionEnd: end })
  assert.ok(!keepsCaret(field('', 0), 'right') && !keepsCaret(field('', 0), 'left'))
  assert.ok(!keepsCaret(field('zelda', 5), 'right') && keepsCaret(field('zelda', 5), 'left'))
  assert.ok(keepsCaret(field('zelda', 2), 'right') && keepsCaret(field('zelda', 2), 'left'))
  assert.ok(keepsCaret(field('zelda', 0, 5), 'right'), 'with a selection, the arrow only clears the selection')
  assert.ok(!keepsCaret(field('zelda', 2), 'down') && keepsCaret(field('zelda', 2), 'down', true))
  assert.ok(keepsCaret(field('2026-01-01', null), 'right') && !keepsCaret(field('2026-01-01', null), 'up'))
})

test('automatic collections', () => {
  const now = 1e9
  const item = (id: string, more: object) => ({ id, name: id, source: 'steam' as const, hue: 1, ...more })
  const items = [item('a', { last: 5, seconds: 10 }), item('b', { last: 9, seconds: 90, added: now - 60 }), item('c', { added: now - 1e8 })]
  assert.deepEqual(AUTO.last(items).map((i) => i.id), ['b', 'a'])
  assert.deepEqual(AUTO.most(items).map((i) => i.id), ['b', 'a'])
  assert.deepEqual(AUTO.new(items, now).map((i) => i.id), ['b'])
})

test('search also looks at the badge and custom fields, after the names', () => {
  const items = [{ name: 'Portal 2', badge: 'Coop' }, { name: 'Coop Game' }, { name: 'Dota 2', fields: [['Score', 'ten']] as [string, string][] }]
  assert.deepEqual(search('coop', items).map((i) => i.name), ['Coop Game', 'Portal 2'])
  assert.deepEqual(search('score ten', items).map((i) => i.name), ['Dota 2'])
})

test('a theme only changes what it may and does not reach the internet', () => {
  assert.deepEqual(themeLook({ accent: '#112233', color: 'red', theme: 'neon', corners: 'round', image: 'C:/x.png', toString: 1 }), { accent: '#112233', corners: 'round' })
  assert.deepEqual(themeLook(null), {})
  const css = themeCss(
    `@import url(https://a.b/c.css); /* url("x.png") */ .a { background: url( "background.jpg" ) } .b { background: url(https://a.b/c.png) } .c { background: \\75rl(//a.b) } .d { src: url('../x.woff2') } .e::before { content: "\\201C" }`,
    (n) => `asset:${n}`,
  )
  assert.ok(css.includes('url("asset:background.jpg")'))
  assert.ok(!css.includes('a.b/c') && !css.includes('..'))
  assert.ok(css.includes('"\\201C"'))
})

test('a game being opened is marked in whichever copy, until it runs', () => {
  const item = (id: string, more = {}) => ({ id, name: id, source: 'steam' as const, hue: 0, ...more })
  const games = [item('a', { copies: [item('a2')] }), item('b', { running: true }), item('c')]
  const marked = markStarting(games, new Set(['a2', 'b']))
  assert.deepEqual(marked.map((i) => i.starting ?? false), [true, false, false])
  assert.equal(markStarting(games, new Set()), games)
})
