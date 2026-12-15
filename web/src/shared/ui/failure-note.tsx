/* A refused or failed action told next to what it was about (docs/DESIGN.md
   §8: a reason and a way out), not in a toast that goes away: the core's
   sentence and, when there is one, the action that helps; a failure nobody
   can act on offers its detail to copy instead. */
import { errorDetail, errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'

import { InlineButton } from './button'
import { clipboard } from './context-menu'
import { VisibleText } from './visible-text'

export type WayOut = { label: string; run: () => void }

export function FailureNote({ error, hint, wayOut }: { error: unknown; hint?: string; wayOut?: WayOut }) {
  const detail = errorDetail(error)
  const action = wayOut ?? (detail === null
    ? undefined
    : { label: t('Copy details'), run: () => { void clipboard.write(detail).catch(() => {}) } })
  const message = errorMessage(error)
  if (!hint) {
    return (
      <span role="alert" className="flex flex-wrap items-center gap-x-2 text-xs text-destructive-foreground">
        <VisibleText text={message} />
        {action ? <InlineButton onClick={action.run}>{action.label}</InlineButton> : null}
      </span>
    )
  }
  return (
    <span role="alert" className="flex flex-col gap-0.5 text-xs">
      <span className="flex flex-wrap items-center gap-x-2 text-destructive-foreground">
        <span>{hint}</span>
        {action ? <InlineButton onClick={action.run}>{action.label}</InlineButton> : null}
      </span>
      <span className="break-all text-2xs text-muted-foreground"><VisibleText text={message} /></span>
    </span>
  )
}
