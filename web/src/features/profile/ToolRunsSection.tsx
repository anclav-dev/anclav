/* «Runs» (ADR 0038): what the machine ran on this computer, newest first —
   the program and its arguments, the project, how it ended, how it was
   allowed, when. Paginated at 5 rows per page with stable height and scroll. */
import { useState } from 'react'
import { HistoryIcon } from 'lucide-react'

import type { ToolRun } from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, slicePage } from '~/shared/lib/pagination'
import { agoWords } from '~/shared/profile-words'
import { InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { allowedByWords, commandLine, runResultTone, runResultWords } from './computer-tools-words'
import { useToolRuns } from './useComputerTools'

export function ToolRunsSection({ profileId }: { profileId: string }) {
  const { runs, error, retry } = useToolRuns(profileId)
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)
  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }
  const sliced = runs === null ? null : slicePage(runs, page, INLINE_PAGE_SIZE)
  if (runs && runs.length > 0 && sliced && page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection title={t('Runs')} icon={<HistoryIcon aria-hidden />}>
      {runs === null && error ? (
        <SettingsNote>
          <p className="flex flex-wrap items-center gap-x-3">
            <span><VisibleText text={error} /></span>
            <InlineButton tone="muted" onClick={retry}>{t('Retry')}</InlineButton>
          </p>
        </SettingsNote>
      ) : runs === null || sliced === null ? (
        <div className="px-4 py-2"><RowsSkeleton rows={3} label={t('Loading runs')} /></div>
      ) : runs.length === 0 ? (
        <SettingsNote>{t('Nothing has run on this computer yet')}</SettingsNote>
      ) : (
        <>
          <PaginatedBody
            divided
            active={sliced.totalPages > 1}
            isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            page={sliced.page}
            resetKey={profileId}
          >
            {sliced.items.map(run => <RunRow key={run.id} run={run} />)}
          </PaginatedBody>
          <PaginationBar
            page={sliced.page}
            totalPages={sliced.totalPages}
            from={sliced.from}
            to={sliced.to}
            total={runs.length}
            label={t('Tool run pages')}
            onPage={next => setPage(clampPage(next, sliced.totalPages))}
          />
        </>
      )}
    </SettingsSection>
  )
}

function RunRow({ run }: { run: ToolRun }) {
  const line = commandLine(run.toolName, run.args)
  return (
    <div data-tool-run={run.result} className="flex min-w-0 items-center gap-3 px-4 py-2.5">
      <Dot tone={runResultTone(run.result)} aria-hidden />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="truncate font-mono text-xs text-foreground"><VisibleText text={line} /></span>
        <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 text-2xs text-muted-foreground">
          <span className="truncate font-mono"><VisibleText text={run.project} /></span>
          <span aria-hidden>·</span>
          <span>{runResultWords(run.result)}</span>
          {run.allowedBy ? (
            <>
              <span aria-hidden>·</span>
              <span>{allowedByWords(run.allowedBy)}</span>
            </>
          ) : null}
        </span>
      </div>
      <span className="shrink-0 text-2xs text-muted-foreground tabular-nums">{agoWords(run.at)}</span>
    </div>
  )
}
