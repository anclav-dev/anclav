/* Structural preloaders for interactive work surfaces: terminal panes,
   code/diff viewers, and browser viewports. */
import type { CSSProperties } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'

import { Skeleton, skeletonStatusProps } from './skeleton'

const CODE_WIDTHS = ['w-2/5', 'w-4/5', 'w-3/5', 'w-1/2', 'w-3/4', 'w-1/3', 'w-2/3', 'w-3/5'] as const
const TERMINAL_WIDTHS = ['w-2/5', 'w-3/5', 'w-1/2', 'w-2/3', 'w-1/3'] as const

/** Placeholder matching a terminal surface: quiet prompt + command/output lines. */
export function TerminalLinesSkeleton({
  lines = 4,
  label = t('Loading'),
  decorative = false,
  className,
  style,
}: {
  lines?: number
  label?: string
  decorative?: boolean
  className?: string
  style?: CSSProperties
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="terminal-skeleton"
      style={style}
      className={cn('flex flex-col gap-2.5 p-3', className)}
    >
      {Array.from({ length: lines }, (_, i) => (
        <div key={i} className="flex items-center gap-2">
          {i === 0 || i === lines - 1 ? <Skeleton className="h-3 w-8 shrink-0" /> : null}
          <Skeleton className={cn('h-3', TERMINAL_WIDTHS[i % TERMINAL_WIDTHS.length])} />
        </div>
      ))}
    </div>
  )
}

/** Placeholder matching `FilePreview` / `DiffView`: optional 36 px head bar +
 *  line-numbered code lines. */
export function CodeLinesSkeleton({
  lines = 8,
  withHeader = true,
  label = t('Loading the file'),
  decorative = false,
  className,
}: {
  lines?: number
  withHeader?: boolean
  label?: string
  decorative?: boolean
  className?: string
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="code-skeleton"
      className={cn('flex min-h-0 flex-1 flex-col', className)}
    >
      {withHeader ? (
        <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-border/60 px-3">
          <div className="flex items-center gap-2">
            <Skeleton className="size-4" />
            <Skeleton className="h-3 w-36" />
            <Skeleton className="h-2.5 w-20" />
          </div>
          <div className="flex items-center gap-1.5">
            <Skeleton shape="control" className="h-6 w-14" />
            <Skeleton shape="control" className="h-6 w-14" />
          </div>
        </div>
      ) : null}
      <div className="flex flex-col gap-2.5 p-4">
        {Array.from({ length: lines }, (_, i) => (
          <div key={i} className="flex items-center gap-3">
            <Skeleton className="h-2.5 w-6 shrink-0" />
            <Skeleton className={cn('h-3', CODE_WIDTHS[i % CODE_WIDTHS.length])} />
          </div>
        ))}
      </div>
    </div>
  )
}

/** Placeholder matching a starting or loading browser viewport: top tab/address
 *  chrome strip and calm page skeleton inside a bordered stage. */
export function BrowserCanvasSkeleton({
  label = t('Starting the browser'),
  decorative = false,
  className,
}: {
  label?: string
  decorative?: boolean
  className?: string
}) {
  return (
    <div
      {...skeletonStatusProps(label, decorative)}
      data-slot="browser-skeleton"
      className={cn('flex min-h-0 flex-1 flex-col bg-background', className)}
    >
      <div className="flex h-9 shrink-0 items-center gap-2 border-b border-border/60 bg-background px-3">
        <div className="flex items-center gap-1.5">
          <Skeleton shape="control" className="size-5" />
          <Skeleton shape="control" className="size-5" />
          <Skeleton shape="control" className="size-5" />
        </div>
        <Skeleton shape="control" className="h-6 max-w-xl flex-1" />
        <Skeleton shape="control" className="size-5 shrink-0" />
      </div>
      <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-5 p-8">
        <Skeleton className="h-6 w-56" />
        <div className="space-y-2.5">
          <Skeleton className="h-3 w-full" />
          <Skeleton className="h-3 w-4/5" />
          <Skeleton className="h-3 w-3/5" />
        </div>
        <div className="grid grid-cols-1 gap-3 pt-2 sm:grid-cols-2">
          <div className="space-y-2 rounded-2xl stage-panel p-4">
            <Skeleton className="h-3.5 w-28" />
            <Skeleton className="h-2.5 w-4/5" />
            <Skeleton className="h-2.5 w-3/5" />
          </div>
          <div className="space-y-2 rounded-2xl stage-panel p-4">
            <Skeleton className="h-3.5 w-32" />
            <Skeleton className="h-2.5 w-3/4" />
            <Skeleton className="h-2.5 w-1/2" />
          </div>
        </div>
      </div>
    </div>
  )
}
