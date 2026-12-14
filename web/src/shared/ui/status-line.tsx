/* One status line: «dot · word · detail».

   Instead of an icon, a banner and a raw error that said the same thing
   three times. The look is T3's status line (`statusDotNode` + `headline ·
   detail`, `text-xs text-muted-foreground`). Words and colour — from
   `shared/lib/tone`; the raw error text does not go here but under a collapsed
   «Details» (`Fold`). An action (for example, «Check again») stands in the
   same line on the right. */
import type { ReactNode } from 'react'

import { dotClass, type Tone } from '~/shared/lib/tone'
import { cn } from '~/shared/lib/cn'
import { Dot } from '~/shared/ui/dot'

export function StatusLine({ tone, headline, detail, action, icon, className, live = true }: {
  tone: Tone
  headline: ReactNode
  /** A mark in place of the dot (an information line: nothing to be well or unwell). */
  icon?: ReactNode
  detail?: ReactNode
  action?: ReactNode
  className?: string
  /** Read aloud on change (`aria-live`). */
  live?: boolean
}) {
  const dot = dotClass(tone)
  return (
    <div className={cn('flex flex-wrap items-center gap-x-3 gap-y-1.5', className)}>
      <span className="flex min-w-0 flex-1 basis-48 items-start gap-1.5 text-xs leading-normal text-muted-foreground"
        role={live ? 'status' : undefined}>
        {icon ? (
          <span aria-hidden className="flex h-[1.5em] shrink-0 items-center [&_svg]:size-3">{icon}</span>
        ) : dot ? (
          <span className="flex h-[1.5em] shrink-0 items-center">
            <Dot aria-hidden className={dot} />
          </span>
        ) : null}
        <span className="min-w-0 [overflow-wrap:anywhere]">
          <span className={cn('font-medium', tone === 'bad' ? 'text-destructive-foreground' : 'text-foreground')}>
            {headline}
          </span>
          {detail ? <> · {detail}</> : null}
        </span>
      </span>
      {action ? <span className="flex shrink-0 items-center gap-2">{action}</span> : null}
    </div>
  )
}
