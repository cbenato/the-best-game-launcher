import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { test } from 'node:test'
import { pt } from '../src/pt.ts'
import { translateCore } from '../src/i18n.ts'

const src = new URL('../src/', import.meta.url)
const used = new Set<string>()
for (const file of readdirSync(src).filter((f) => /\.tsx?$/.test(f) && f !== 'i18n.ts')) {
  const text = readFileSync(new URL(file, src), 'utf8')
  for (const [, single, double] of text.matchAll(/\bt\((?:'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)")/g)) used.add((single ?? double).replace(/\\(.)/g, '$1'))
}

test('every text on screen has a translation', () => {
  assert.ok(used.size > 200)
  assert.deepEqual([...used].filter((key) => !(key in pt)), [])
})

test('translations keep the gaps', () => {
  const gaps = (s: string) => [...s.matchAll(/\{\w+\}/g)].map(String).sort()
  for (const [key, text] of Object.entries(pt)) assert.deepEqual(gaps(text), gaps(key), key)
})

test('core messages', () => {
  assert.equal(translateCore('Steam was not found in C:\\Steam (x86)', pt), 'Steam não encontrada em C:\\Steam (x86)')
  assert.equal(translateCore('Epic: not installed', pt), 'Epic: não está instalado')
  assert.equal(translateCore('Something new', pt), 'Something new')
})
