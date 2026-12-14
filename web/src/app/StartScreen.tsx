/* The start screen (veil's, `web/src-tauri/start/`): the window's black, the
   wordmark large in the middle, one quiet line under it — what the app is
   doing, or why it could not start with a way to try again. Drawn only when
   starting takes longer than a moment (`start-screen-delay.ts`), so a quick
   start never flashes it; gone the moment the app is ready. Kept light: no
   image, its own few classes, nothing loaded for it. */
import { type ReactNode, useEffect, useState } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { Wordmark } from '~/shared/ui/wordmark'

/** Drawn once already: the shell's own screen takes over the early one
 *  without fading in again. */
let drawn = false

export function StartScreen({ status, failure, onRetry, children }: {
  /** What the app is doing; none before the language is read. */
  status?: string
  /** Why it could not start; the line says it and «Retry» follows. */
  failure?: string
  onRetry?: () => void
  /** What the person can do here beyond «Retry» (the first run without a
   *  guest image, `app/NoImageScreen.tsx`). */
  children?: ReactNode
}) {
  const [again] = useState(() => drawn)
  useEffect(() => { drawn = true }, [])
  return (
    <div data-start-screen aria-busy={failure ? undefined : true}
      className={cn('fixed inset-0 z-gate flex flex-col items-center justify-center gap-6 bg-chrome px-6',
        !again && 'animate-in fade-in-0 duration-surface ease-out motion-reduce:animate-none')}>
      {/* The window is dragged by its top, as everywhere. */}
      <div data-tauri-drag-region aria-hidden className="absolute inset-x-0 top-0 h-(--workspace-topbar-height)" />
      <Wordmark large className={cn('transition-opacity duration-surface', failure && 'opacity-50')} />
      <div className="flex min-h-20 max-w-dialog-sm flex-col items-center gap-3 text-center">
        <p role="status" className={cn('select-text text-sm', failure ? 'text-foreground' : 'text-muted-foreground')}>
          {failure ?? status}
        </p>
        {failure && onRetry ? <Button variant="outline" size="sm" onClick={onRetry}>{t('Retry')}</Button> : null}
        {children}
      </div>
    </div>
  )
}
