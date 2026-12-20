/* The start screen (veil's, `web/src-tauri/start/`): the window's dark chrome,
   the wordmark large in the middle with a soft entrance, a quiet indeterminate
   loading bar, and one stable status line under it — smoothed across fast
   startup stages so the footer text never strobes or jumps before fading out. */
import { type ReactNode, useEffect, useState } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { Wordmark } from '~/shared/ui/wordmark'

import {
  getLastStartStatus,
  markStartScreenShown,
  recordStartStatus,
  START_STATUS_HOLD_MS,
  wasStartScreenShown,
} from './start-screen-delay'

export function StartScreen({
  status,
  failure,
  exiting = false,
  statusHoldMs = START_STATUS_HOLD_MS,
  onRetry,
  children,
}: {
  /** What the app is doing; none before the language is read. */
  status?: string
  /** Why it could not start; the line says it and «Retry» follows. */
  failure?: string
  /** Smoothly fades out the preloader over the ready app shell. */
  exiting?: boolean
  /** Minimum ms to keep a status line before swapping to a newer stage. */
  statusHoldMs?: number
  onRetry?: () => void
  /** What the person can do here beyond «Retry» (the first run without a
   *  guest image, `app/NoImageScreen.tsx`). */
  children?: ReactNode
}) {
  const [again] = useState(() => wasStartScreenShown())
  const [shownStatus, setShownStatus] = useState<string | undefined>(() => {
    const prev = getLastStartStatus().text
    if (prev) return prev
    if (status) {
      recordStartStatus(status)
      return status
    }
    return undefined
  })

  useEffect(() => {
    markStartScreenShown()
  }, [])

  useEffect(() => {
    if (!status || status === shownStatus) return
    if (!shownStatus) {
      recordStartStatus(status)
      const id = setTimeout(() => setShownStatus(status), 0)
      return () => clearTimeout(id)
    }
    const elapsed = performance.now() - getLastStartStatus().shownAt
    const wait = Math.max(0, statusHoldMs - elapsed)
    const id = setTimeout(() => {
      recordStartStatus(status)
      setShownStatus(status)
    }, wait)
    return () => clearTimeout(id)
  }, [status, shownStatus, statusHoldMs])

  const line = failure ?? shownStatus
  return (
    <div
      data-start-screen={exiting ? undefined : ''}
      data-start-exiting={exiting ? '' : undefined}
      aria-hidden={exiting || undefined}
      aria-busy={failure || exiting ? undefined : true}
      className={cn(
        'fixed inset-0 z-gate flex flex-col items-center justify-center gap-6 bg-chrome px-6 transition-[opacity,scale] duration-surface ease-out motion-reduce:transition-none',
        exiting ? 'pointer-events-none scale-[1.015] opacity-0' : 'scale-100 opacity-100',
      )}
    >
      {/* The window is dragged by its top, as everywhere. */}
      <div data-tauri-drag-region aria-hidden className="absolute inset-x-0 top-0 h-(--workspace-topbar-height)" />
      <div className={cn('flex flex-col items-center gap-5', !again && !exiting && 'animate-enter motion-reduce:animate-none')}>
        <Wordmark large className={cn('transition-opacity duration-surface', failure && 'opacity-50')} />
        <div
          aria-hidden
          className={cn(
            'start-progress-track transition-opacity duration-surface',
            failure || exiting ? 'opacity-0' : 'opacity-100',
          )}
        >
          {!failure ? <div className="start-progress-bar" /> : null}
        </div>
        <div className="flex min-h-16 max-w-dialog-sm flex-col items-center gap-3 text-center">
          <div className="flex min-h-5 items-center justify-center">
            <p
              role={!exiting && (failure || status) ? 'status' : undefined}
              className={cn('select-text text-sm', failure ? 'text-foreground' : 'text-muted-foreground')}
            >
              {line ? (
                <span
                  key={failure ? `err:${failure}` : line}
                  className="inline-block animate-section-in motion-reduce:animate-none"
                >
                  {line}
                </span>
              ) : null}
            </p>
          </div>
          {!exiting && failure && onRetry ? <Button variant="outline" size="sm" onClick={onRetry}>{t('Retry')}</Button> : null}
          {!exiting ? children : null}
        </div>
      </div>
    </div>
  )
}
