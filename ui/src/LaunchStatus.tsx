import { useEffect, useRef, useState } from 'react'
import Button from './Button'
import { cancelLaunch, onLaunchStep, type LaunchStep } from './api'
import { t } from './i18n'

const TEXT: Record<Exclude<LaunchStep, 'done'>, string> = {
  before: t('Running the program set to run first…'),
  opening: t('Starting the game…'),
  waiting: t('Waiting for the game. The store may be updating it.'),
  running: t('Game running. Tracking your time.'),
}

/** Opening steps, with the option to give up. */
export default function LaunchStatus({ nameOf }: { nameOf: (id: string) => string }) {
  const [now, setNow] = useState<{ id: string; step: LaunchStep }>()
  const timer = useRef(0)
  useEffect(
    () =>
      onLaunchStep((id, step) => {
        clearTimeout(timer.current)
        setNow(step === 'done' ? undefined : { id, step })
        if (step === 'running') timer.current = window.setTimeout(() => setNow(undefined), 4000)
      }),
    [],
  )
  if (!now || now.step === 'done') return null
  return (
    <aside className="launching" role="status">
      <span>
        <b>{nameOf(now.id)}</b>
        {TEXT[now.step]}
      </span>
      {now.step !== 'running' && (
        <Button
          onClick={() => {
            // With the store already called, only closes the notice: the game is still awaited.
            if (now.step !== 'waiting') cancelLaunch(now.id)
            setNow(undefined)
          }}
        >
          {now.step === 'waiting' ? t('Close') : t('Cancel')}
        </Button>
      )}
    </aside>
  )
}
