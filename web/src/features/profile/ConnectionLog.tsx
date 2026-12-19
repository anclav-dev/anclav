/* The machine's «Connection log» on the Network tab: shows recent outbound
   connections and refusals grouped by consecutive identical entries
   (`connection-groups`), paginated at 5 rows per page inline with a compact
   Geist pagination bar, and opens a full-workspace filtered view from
   «View all». Payloads are never logged. */
import { useState } from 'react'
import { ArrowUpRightIcon, ScrollTextIcon } from 'lucide-react'

import type { ConnectionRow, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clampPage, INLINE_PAGE_SIZE, slicePage } from '~/shared/lib/pagination'
import { whyWords } from '~/shared/network-words'

import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { TableRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { grouped } from './connection-groups'
import { blockHint, CONNECTION_TONE, connectionClock, connectionHostName, connectionVerdictHint, connectionVerdictWord } from './network-views-model'
import { normalizeConnectionHost, useConnectionHostBlock } from './useConnectionHostBlock'
import { useConnections } from './useConnections'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

/** Rows shown in the inline loading skeleton. */
const SKELETON_ROWS = 4

export function ConnectionLogSection({ profileId, blockedHosts, onProfileChange, onOpenAll }: {
  profileId: string
  blockedHosts?: readonly string[]
  onProfileChange?: (next: ProfileDetail) => void
  onOpenAll?: () => void
}) {
  const { rows, error } = useConnections(profileId)
  const { busyHost, isBlocked, toggleHost } = useConnectionHostBlock(profileId, blockedHosts, onProfileChange)
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)

  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }

  const groups = rows === null ? null : grouped(rows)
  const sliced = groups === null ? null : slicePage(groups, page, INLINE_PAGE_SIZE)
  if (sliced !== null && page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection
      title={t('Connection log')}
      icon={<ScrollTextIcon aria-hidden />}
      headerAction={onOpenAll ? (
        <Button size="xs" variant="ghost" onClick={onOpenAll}>
          {t('View all')}
          <ArrowUpRightIcon aria-hidden />
        </Button>
      ) : undefined}
    >
      {error !== null ? (
        <QuietLine text={error} />
      ) : groups === null || sliced === null ? (
        <TableRowsSkeleton rows={SKELETON_ROWS} columns={4} label={t('Loading connections')} />
      ) : groups.length === 0 ? (
        <QuietLine text={t('No connections yet.')} />
      ) : (
        <>
          <PaginatedBody
            className="flex flex-col"
            active={sliced.totalPages > 1}
            isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            page={sliced.page}
            resetKey={profileId}
          >
            {sliced.items.map(({ row, count }, i) => {
              const hostKey = normalizeConnectionHost(row.host)
              return (
                <InlineConnectionRow
                  key={`${row.at}-${row.host}-${sliced.from + i}`}
                  row={row}
                  count={count}
                  blocked={isBlocked(row.host)}
                  busy={busyHost !== null && busyHost === hostKey}
                  anyBusy={busyHost !== null}
                  onToggleBlock={() => toggleHost(row.host)}
                />
              )
            })}
          </PaginatedBody>
          <PaginationBar
            page={sliced.page}
            totalPages={sliced.totalPages}
            from={sliced.from}
            to={sliced.to}
            total={groups.length}
            label={t('Connection pages')}
            onPage={next => setPage(clampPage(next, sliced.totalPages))}
          />
        </>
      )}
    </SettingsSection>
  )
}

function QuietLine({ text }: { text: string }) {
  return <div className="flex min-h-7 items-center px-4 py-2 text-xs text-muted-foreground"><VisibleText text={text} /></div>
}

function InlineConnectionRow({ row, count, blocked, busy, anyBusy, onToggleBlock }: {
  row: ConnectionRow
  count: number
  blocked: boolean
  busy: boolean
  anyBusy: boolean
  onToggleBlock: () => void
}) {
  const canToggle = Boolean(normalizeConnectionHost(row.host))
  return (
    <div className="flex min-h-7 items-center gap-3 px-4 py-1 text-xs">
      <Dot tone={CONNECTION_TONE[row.verdict]} hint={connectionVerdictHint(row.verdict)} aria-label={connectionVerdictWord(row.verdict)} />
      <span className="w-16 shrink-0 font-mono text-2xs text-muted-foreground tabular-nums">
        {connectionClock(row.at)}
      </span>
      <span className="min-w-0 flex-1 truncate font-mono text-foreground">
        <VisibleText text={connectionHostName(row)} />
      </span>
      {count > 1 ? (
          <Hint text={t('The same connection, this many times in a row')}>
            <span className="shrink-0 text-muted-foreground tabular-nums">×{count}</span>
          </Hint>
        ) : null}
      <span className="shrink-0 text-muted-foreground tabular-nums">
        {row.verdict === 'allowed' ? sizeText(row.bytes) : <VisibleText text={whyWords(row.why ?? '', row.preset)} />}
      </span>
      {canToggle ? (
        <Hint wrap text={blockHint(blocked)}>
        <Button size="micro" variant="outline" disabled={anyBusy} onClick={onToggleBlock}>
          {busy ? <Spinner size="xs" /> : null}
          {blocked ? t('Unblock') : t('Block')}
        </Button>
        </Hint>
      ) : null}
    </div>
  )
}
