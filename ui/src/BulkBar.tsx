import { useState } from 'react'
import Button from './Button'
import type { Collection } from './api'
import { STATUS_LABEL, type Status } from './data'
import { t } from './i18n'

export type BulkAction =
  | { type: 'favorite' }
  | { type: 'hide' }
  | { type: 'status'; status: Status | null }
  | { type: 'collection'; id: number }

interface Props {
  count: number
  total: number
  collections: Collection[]
  onAll: () => void
  onRun: (action: BulkAction) => void
  onClose: () => void
}

/** Actions on several games at once. */
export default function BulkBar({ count, total, collections, onAll, onRun, onClose }: Props) {
  const [menu, setMenu] = useState<'status' | 'collection'>()
  const run = (action: BulkAction) => {
    setMenu(undefined)
    onRun(action)
  }
  const off = count === 0
  return (
    <aside className="bulk" data-nav aria-label={t('Edit several games')}>
      {menu && (
        <div className="chips">
          {menu === 'status' && (Object.keys(STATUS_LABEL) as Status[]).map((s) => <button key={s} onClick={() => run({ type: 'status', status: s })}>{STATUS_LABEL[s]}</button>)}
          {menu === 'status' && <button onClick={() => run({ type: 'status', status: null })}>{t('No status')}</button>}
          {menu === 'collection' && collections.map((c) => <button key={c.id} onClick={() => run({ type: 'collection', id: c.id })}>{c.name}</button>)}
        </div>
      )}
      <div className="field">
        <b aria-live="polite">{count === 1 ? t('1 selected') : t('{0} selected', count)}</b>
        <Button icon="select" onClick={onAll}>{count === total ? t('Clear') : t('Select all')}</Button>
        <Button icon="favorite" disabled={off} onClick={() => run({ type: 'favorite' })}>{t('Favorite')}</Button>
        <Button icon="tag" disabled={off} aria-expanded={menu === 'status'} onClick={() => setMenu(menu === 'status' ? undefined : 'status')}>{t('Status')}</Button>
        {collections.length > 0 && (
          <Button icon="copies" disabled={off} aria-expanded={menu === 'collection'} onClick={() => setMenu(menu === 'collection' ? undefined : 'collection')}>{t('Collection')}</Button>
        )}
        <Button icon="hide" disabled={off} onClick={() => run({ type: 'hide' })}>{t('Hide')}</Button>
        <Button variant="primary" onClick={onClose}>{t('Done')}</Button>
      </div>
    </aside>
  )
}
