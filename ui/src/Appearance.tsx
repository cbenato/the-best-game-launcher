import { useState } from 'react'
import Button, { Choices } from './Button'
import { importBackground, pickFile } from './api'
import { defaultLook, type Look, type Prefs } from './prefs'
import ThemePicker from './ThemePicker'
import { t } from './i18n'

const ACCENTS: [string, string][] = [
  ['#3b4cff', t('Blue')],
  ['#8b5cf6', t('Violet')],
  ['#e0457b', t('Pink')],
  ['#e5484d', t('Red')],
  ['#f08c00', t('Orange')],
  ['#2f9e44', t('Green')],
  ['#0c8599', t('Cyan')],
]

type Choice<K extends keyof Look> = [Look[K], string][]
const THEMES: Choice<'theme'> = [['dark', t('Dark')], ['light', t('Light')], ['custom', t('Custom')]]
const FONTS: Choice<'font'> = [['default', t('Default')], ['narrow', t('Narrow')], ['legible', t('Readable')]]
const SIZES: Choice<'size'> = [[0.9, t('Small')], [1, t('Normal')], [1.15, t('Large')], [1.3, t('Huge')]]
const DENSITIES: Choice<'density'> = [['compact', t('Compact')], ['normal', t('Normal')], ['large', t('Roomy')]]
const CORNERS: Choice<'corners'> = [['square', t('Square')], ['soft', t('Soft')], ['round', t('Round')]]
const BACKDROPS: Choice<'backdrop'> = [['none', t('Color only')], ['image', t('My image')], ['slideshow', t('Game art')], ['selected', t('Selected game')]]
const SAVERS: [number, string][] = [[0, t('Never')], [2, '2 min'], [5, '5 min'], [10, '10 min'], [20, '20 min']]

const MOTIONS: Choice<'motion'> = [['full', t('Full')], ['reduced', t('Reduced')], ['off', t('Off')]]

const same = (a: Look, b: Look) => (Object.keys(defaultLook) as (keyof Look)[]).every((k) => a[k] === b[k])

interface Props {
  prefs: Prefs
  onChange: (change: Partial<Prefs>) => void
}

/** Appearance: each change applies right away and is saved on this PC. */
export default function Appearance({ prefs, onChange }: Props) {
  const { look, profiles } = prefs
  const [name, setName] = useState('')
  const [message, setMessage] = useState('')
  const set = (change: Partial<Look>) => onChange({ look: { ...look, ...change } })

  const pickImage = async () => {
    setMessage('')
    try {
      const path = await pickFile('image')
      if (path) set({ image: await importBackground(path), backdrop: 'image' })
    } catch (e) {
      setMessage(String(e))
    }
  }

  const choices = <K extends 'theme' | 'font' | 'size' | 'density' | 'corners' | 'motion' | 'backdrop'>(key: K, label: string, options: Choice<K>) => (
    <Choices label={label} options={options} value={look[key]} onChoose={(value) => (value === 'image' && !look.image ? pickImage() : set({ [key]: value }))} />
  )

  const check = (key: 'contrast' | 'shadow' | 'titles' | 'trailers', label: string) => (
    <label className="check">
      <input type="checkbox" checked={look[key]} onChange={(e) => set({ [key]: e.target.checked })} />
      {label}
    </label>
  )

  return (
    <>
      <div className="option" role="group" aria-label={t('Accent color')}>
        <span>{t('Accent color')}</span>
        <div className="swatches">
          {ACCENTS.map(([color, label]) => (
            <button
              key={color}
              type="button"
              title={label}
              aria-label={label}
              aria-pressed={look.accent === color}
              className={look.accent === color ? 'on' : ''}
              style={{ background: color }}
              onClick={() => set({ accent: color })}
            />
          ))}
          <input type="color" aria-label={t('Another color')} title={t('Another color')} value={look.accent} onChange={(e) => set({ accent: e.target.value })} />
        </div>
      </div>
      {choices('theme', t('Theme'), THEMES)}
      {look.theme === 'custom' && (
        <div className="option">
          <label htmlFor="look-color">{t('Background color')}</label>
          <div className="swatches">
            <input id="look-color" type="color" value={look.color} onChange={(e) => set({ color: e.target.value })} />
          </div>
        </div>
      )}
      {choices('backdrop', t('Window background'), BACKDROPS)}
      {look.backdrop === 'image' && (
        <div className="actions"><Button icon="image" onClick={pickImage}>{t('Change image')}</Button></div>
      )}
      {look.contrast && look.backdrop !== 'none' && <p>{t('With high contrast on, the background is a plain color.')}</p>}
      {choices('font', t('Font'), FONTS)}
      {choices('size', t('Text size'), SIZES)}
      {choices('density', t('Grid'), DENSITIES)}
      {choices('corners', t('Cover corners'), CORNERS)}
      {choices('motion', t('Animations'), MOTIONS)}
      {check('shadow', t('Cover shadows'))}
      {check('titles', t('Show the name below the cover'))}
      <Choices label={t('Screen saver, with game art and trailers')} options={SAVERS} value={prefs.saver} onChoose={(saver) => onChange({ saver })} />
      {check('trailers', t('Play the trailer, muted, when you stop on a game'))}
      {look.trailers && look.motion !== 'full' && <p>{t('Trailers only play with full animations.')}</p>}
      {check('contrast', t('High contrast'))}
      <p role="status">{message}</p>

      <ThemePicker prefs={prefs} onChange={onChange} />

      <h3>{t('Saved looks')}</h3>
      <p>{t('Save the current look with a name to switch later, here or with Ctrl+K.')}</p>
      <ul className="rows">
        {profiles.map((p) => (
          <li key={p.name}>
            <span>{p.name}</span>
            <Button aria-pressed={same(p.look, look)} icon={same(p.look, look) ? 'check' : undefined} onClick={() => onChange({ look: p.look })}>
              {same(p.look, look) ? t('In use') : t('Use')}
            </Button>
            <Button icon="trash" variant="danger" aria-label={t('Delete the {0} look', p.name)} onClick={() => onChange({ profiles: profiles.filter((o) => o !== p) })}>
              {t('Delete')}
            </Button>
          </li>
        ))}
      </ul>
      <form
        className="field"
        onSubmit={(e) => {
          e.preventDefault()
          const profile = { name: name.trim(), look }
          if (!profile.name) return
          // The same name updates the profile.
          onChange({ profiles: [...profiles.filter((p) => p.name !== profile.name), profile] })
          setName('')
        }}
      >
        <input aria-label={t('Look name')} placeholder={t('Look name')} maxLength={40} value={name} onChange={(e) => setName(e.target.value)} />
        <Button type="submit" variant="primary" disabled={!name.trim()}>{t('Save look')}</Button>
      </form>
      <div className="actions">
        <Button icon="undo" onClick={() => onChange({ look: defaultLook })}>{t('Back to the default look')}</Button>
      </div>
    </>
  )
}
