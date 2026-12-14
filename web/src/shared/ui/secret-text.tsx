/* A value that is blurred until the person asks for it: a button over the text,
   the same width shown or not, so the layout does not jump. A click shows it,
   another hides it; so does leaving the tab (the panel unmounts) or the window.
   The text is never in a tooltip or a label. */
import { useEffect, useState } from 'react'

import { cn } from '~/shared/lib/cn'
import { InlineButton } from '~/shared/ui/button'

export function SecretText({ text, showLabel }: {
  text: string
  /** The button's name while hidden («Show the address»). */
  showLabel: string
}) {
  const [shown, setShown] = useState(false)
  useEffect(() => {
    const hide = () => { if (document.hidden) setShown(false) }
    document.addEventListener('visibilitychange', hide)
    return () => document.removeEventListener('visibilitychange', hide)
  }, [])
  return (
    <InlineButton tone="quiet" aria-label={shown ? undefined : showLabel} onClick={() => setShown(s => !s)}>
      <span className={cn('transition-[filter]', !shown && 'select-none blur-sm')}>{text}</span>
    </InlineButton>
  )
}
