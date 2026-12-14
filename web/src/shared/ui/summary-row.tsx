/* One row of a summary (a profile's Overview card, the Device tab's first
   row): its icon, its name and one quiet line of values beside it, as a
   profile's line in the list reads; a status dot before the values when the
   row has a state; one short hint under it where a question may arise; its one action on the right. A settings row underneath,
   so it has the other tabs' size. */
import type { ReactNode } from 'react'

import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'

/** What joins the values of a summary line. */
export const SEP = ' · '

export function SummaryRow({ icon, title, dot, summary, after, hint, control, children }: {
  icon: ReactNode
  title: string
  dot?: ReactNode
  /** The values, joined with « · » (`overview-words`); `null` while they come. */
  summary: string | null
  /** What follows them that is not plain text (an address kept hidden, a
   *  way to copy why it is not known). */
  after?: ReactNode
  hint?: ReactNode
  control?: ReactNode
  /** What folds out under the row (the privacy check's findings). */
  children?: ReactNode
}) {
  return (
    <SettingsRow icon={icon} description={hint} control={control}
      title={
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="shrink-0">{title}</span>
          {dot}
          {summary === null
            ? <Skeleton className="h-3 w-40" />
            : (
              <span className="min-w-0 truncate text-xs font-normal text-muted-foreground tabular-nums">
                {summary}
                {after ? <>{summary ? SEP : null}{after}</> : null}
              </span>
            )}
        </span>
      }>
      {children}
    </SettingsRow>
  )
}
