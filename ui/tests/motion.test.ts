import assert from 'node:assert/strict'
import { test } from 'node:test'
import { distance, step } from '../src/motion.ts'

const run = (hz: number, ms: number, v = 0) => {
  let s = { d: 300, v }
  for (let n = 0; n < Math.round((ms / 1000) * hz); n++) {
    s = step(s, 1 / hz)
    assert.ok(s.d >= 0, 'overshot the destination')
  }
  return s.d
}

test('the selection arrives quickly, without overshooting, and the same on any monitor', () => {
  assert.ok(run(60, 200) < 300 * 0.06)
  assert.ok(Math.abs(run(60, 100) - run(164, 100)) < 4)
})

test('scrolling: only as needed, with margin, or centered', () => {
  assert.equal(distance([100, 200], [0, 1000], 24, false), 0)
  assert.equal(distance([980, 1080], [0, 1000], 24, false), 104)
  assert.equal(distance([-50, 50], [0, 1000], 24, false), -74)
  assert.equal(distance([700, 900], [0, 1000], 24, true), 300)
  // Larger than the area: shows the start.
  assert.equal(distance([300, 2300], [0, 1000], 24, false), 300)
})
