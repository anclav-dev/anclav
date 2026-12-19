/* A primary action of a card that pops up by itself (a page a machine asks to
   open, a tool it asks to run): it does nothing for its first `armMs`, so a
   click meant for what was under the card does not answer it. */
import { useEffect, useState } from 'react'

import { Button } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'

import { armed } from './program-pages'

export function ArmedButton({ armMs, busy, variant, onConfirm, children }: {
  armMs: number
  busy?: boolean
  /** `outline` for a second action beside the main one. */
  variant?: 'default' | 'outline'
  onConfirm: () => void
  children: string
}) {
  const [shownAt] = useState(() => Date.now())
  const [ready, setReady] = useState(armMs <= 0)
  useEffect(() => {
    if (armMs <= 0) return
    const timer = setTimeout(() => setReady(true), armMs)
    return () => clearTimeout(timer)
  }, [armMs])
  return (
    <Button variant={variant} disabled={!ready || busy} onClick={() => { if (armed(shownAt, Date.now(), armMs)) onConfirm() }}>
      {busy ? <Spinner /> : null}
      {children}
    </Button>
  )
}
