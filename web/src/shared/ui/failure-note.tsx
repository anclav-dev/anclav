/* A refused or failed action told next to what it was about (docs/DESIGN.md
   §8: a reason and a way out), not in a toast that goes away: the core's
   sentence and, when there is one, the action that helps; a failure nobody
   can act on offers its detail to copy and an optional redacted report instead. */
import { useState } from 'react'

import { CoreError, errorDetail, errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'

import { InlineButton } from './button'
import { clipboard } from './context-menu'
import { ErrorReportDialog } from './ErrorReportDialog'
import { VisibleText } from './visible-text'

export type WayOut = { label: string; run: () => void }

function errorCode(error: unknown): string | null {
  return error instanceof CoreError ? error.code : null
}

export function FailureNote({ error, hint, wayOut, showDetail = false }: {
  error: unknown
  hint?: string
  wayOut?: WayOut
  showDetail?: boolean
}) {
  const [reportOpen, setReportOpen] = useState(false)
  const detail = errorDetail(error)
  const copyAction = detail === null
    ? undefined
    : { label: t('Copy details'), run: () => { void clipboard.write(detail).catch(() => {}) } }
  const action = wayOut ?? copyAction
  const message = errorMessage(error)
  const reportButton = detail !== null
    ? <InlineButton tone="muted" onClick={() => setReportOpen(true)}>{t('Report…')}</InlineButton>
    : null
  const reportDialog = reportOpen && detail !== null ? (
    <ErrorReportDialog
      open={reportOpen}
      code={errorCode(error)}
      message={message}
      detail={detail}
      onClose={() => setReportOpen(false)}
    />
  ) : null
  const detailLine = showDetail && detail && detail !== message ? (
    <span className="max-w-lg break-words font-mono text-2xs text-muted-foreground"><VisibleText text={detail} /></span>
  ) : null
  if (!hint) {
    return (
      <>
        <span role="alert" className="flex flex-col gap-1 text-xs">
          <span className="flex flex-wrap items-center gap-x-2 text-destructive-foreground">
            <VisibleText text={message} />
            {action ? <InlineButton onClick={action.run}>{action.label}</InlineButton> : null}
            {showDetail && wayOut && copyAction ? <InlineButton tone="muted" onClick={copyAction.run}>{copyAction.label}</InlineButton> : null}
            {reportButton}
          </span>
          {detailLine}
        </span>
        {reportDialog}
      </>
    )
  }
  return (
    <>
      <span role="alert" className="flex flex-col gap-0.5 text-xs">
        <span className="flex flex-wrap items-center gap-x-2 text-destructive-foreground">
          <span>{hint}</span>
          {action ? <InlineButton onClick={action.run}>{action.label}</InlineButton> : null}
          {showDetail && wayOut && copyAction ? <InlineButton tone="muted" onClick={copyAction.run}>{copyAction.label}</InlineButton> : null}
          {reportButton}
        </span>
        <span className="break-all text-2xs text-muted-foreground"><VisibleText text={message} /></span>
        {detailLine}
      </span>
      {reportDialog}
    </>
  )
}
