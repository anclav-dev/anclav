/* Full-workspace «Connection log» view inside the profile Network section:
   a header closed by «✕» or Esc (`SubviewHeader`), search by host/agent/reason, All/Allowed/Blocked filter
   pills with live counts, structured rows with badges, 20-row Geist pagination,
   and «Show more» when older entries remain in the core. */
import { useState } from 'react'
import { ScrollTextIcon } from 'lucide-react'

import type { ConnectionRow, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clampPage, FULL_PAGE_SIZE, slicePage } from '~/shared/lib/pagination'
import { whyWords } from '~/shared/network-words'

import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { SearchInput } from '~/shared/ui/input-group'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { TableRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { SummaryRow } from '~/shared/ui/summary-row'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { grouped } from './connection-groups'
import { blockHint, CONNECTION_TONE, connectionClock, connectionCounts, connectionHostName, connectionsSummary, connectionVerdictHint, connectionVerdictWord, filterConnections, type ConnectionStatusFilter } from './network-views-model'
import { SubviewHeader } from './SubviewHeader'
import { normalizeConnectionHost, useConnectionHostBlock } from './useConnectionHostBlock'
import { useConnections } from './useConnections'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

const SKELETON_ROWS = 8
const STATUS_OPTIONS: readonly ConnectionStatusFilter[] = ['all', 'allowed', 'blocked']

const VERDICT_BADGE: Record<ConnectionRow['verdict'], 'success' | 'error' | 'warning'> = {
  allowed: 'success',
  refused: 'error',
  failed: 'warning',
}

export function ConnectionsFullView({ profileId, blockedHosts, onProfileChange, onClose }: {
  profileId: string
  blockedHosts?: readonly string[]
  onProfileChange?: (next: ProfileDetail) => void
  onClose: () => void
}) {
  const { rows, error, more, loadMore } = useConnections(profileId)
  const { busyHost, isBlocked, toggleHost } = useConnectionHostBlock(profileId, blockedHosts, onProfileChange)
  const [query, setQuery] = useState('')
  const [status, setStatus] = useState<ConnectionStatusFilter>('all')
  const [page, setPage] = useState(1)

  const groups = rows === null ? null : grouped(rows)
  const counts = groups === null ? { all: 0, allowed: 0, blocked: 0 } : connectionCounts(groups)
  const filtered = groups === null ? [] : filterConnections(groups, { query, status })
  const sliced = slicePage(filtered, page, FULL_PAGE_SIZE)
  if (filtered.length > 0 && page !== sliced.page) {
    setPage(sliced.page)
  }

  const resetFilters = () => {
    setQuery('')
    setStatus('all')
    setPage(1)
  }

  return (
    <div className="flex flex-col gap-6">
      <SubviewHeader
        icon={<ScrollTextIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
        title={t('Connection log')}
        onClose={onClose}
      >
        {more ? (
          <Button size="xs" variant="outline" onClick={loadMore}>
            {t('Show more')}
          </Button>
        ) : null}
      </SubviewHeader>

      <SettingsSection>
        {error !== null ? (
          <div className="px-4 py-3 text-xs text-muted-foreground">{error}</div>
        ) : groups === null ? (
          <TableRowsSkeleton rows={SKELETON_ROWS} columns={4} label={t('Loading connections')} />
        ) : groups.length === 0 ? (
          <div className="px-4 py-3 text-xs text-muted-foreground">{t('No connections yet.')}</div>
        ) : (
          <>
            <SummaryRow
              icon={<ScrollTextIcon />}
              title={t('Recent activity')}
              summary={connectionsSummary(groups)}
              hint={t('Where the machine connected, and what was refused.')}
            />
            <ConnectionsFilters
              query={query}
              status={status}
              counts={counts}
              onQuery={next => { setQuery(next); setPage(1) }}
              onStatus={next => { setStatus(next); setPage(1) }}
            />
            {filtered.length === 0 ? (
              <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-3 text-xs text-muted-foreground sm:px-4">
                <span>{t('No connections match the current filters.')}</span>
                <Button size="xs" variant="outline" onClick={resetFilters}>
                  {t('Reset filters')}
                </Button>
              </div>
            ) : (
              <PaginatedBody
                active={sliced.totalPages > 1}
                isFullPage={sliced.items.length === FULL_PAGE_SIZE}
                page={sliced.page}
                resetKey={`${profileId}:${query}:${status}`}
              >
                {sliced.items.map(({ row, count }, i) => {
                  const hostKey = normalizeConnectionHost(row.host)
                  return (
                    <FullConnectionRow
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
            )}
            <PaginationBar
              page={sliced.page}
              totalPages={sliced.totalPages}
              from={sliced.from}
              to={sliced.to}
              total={filtered.length}
              label={t('Connection pages')}
              onPage={next => setPage(clampPage(next, sliced.totalPages))}
            />
          </>
        )}
      </SettingsSection>
    </div>
  )
}

function ConnectionsFilters({ query, status, counts, onQuery, onStatus }: {
  query: string
  status: ConnectionStatusFilter
  counts: { all: number; allowed: number; blocked: number }
  onQuery: (next: string) => void
  onStatus: (next: ConnectionStatusFilter) => void
}) {
  return (
    <div className="flex flex-wrap items-center gap-2 px-3 py-2.5 sm:px-4">
      <SearchInput
        className="min-w-44 flex-1"
        placeholder={t('Filter by host, agent, or reason…')}
        value={query}
        onChange={e => onQuery(e.target.value)}
        aria-label={t('Filter connections')}
      />
      <ToggleGroup
        aria-label={t('Filter by status')}
        value={[status]}
        onValueChange={next => {
          const picked = STATUS_OPTIONS.find(opt => next.includes(opt) && opt !== status)
          if (picked) onStatus(picked)
        }}
      >
        <Toggle value="all">
          <span>{t('All')}</span>
          <span className="text-2xs text-muted-foreground tabular-nums">{counts.all}</span>
        </Toggle>
        <Toggle value="allowed">
          <span>{t('Allowed')}</span>
          <span className="text-2xs text-muted-foreground tabular-nums">{counts.allowed}</span>
        </Toggle>
        <Toggle value="blocked">
          <span>{t('Blocked')}</span>
          <span className="text-2xs text-muted-foreground tabular-nums">{counts.blocked}</span>
        </Toggle>
      </ToggleGroup>
    </div>
  )
}

function FullConnectionRow({ row, count, blocked, busy, anyBusy, onToggleBlock }: {
  row: ConnectionRow
  count: number
  blocked: boolean
  busy: boolean
  anyBusy: boolean
  onToggleBlock: () => void
}) {
  const verdictText = connectionVerdictWord(row.verdict)
  const detail = row.verdict === 'allowed' ? sizeText(row.bytes) : whyWords(row.why ?? '', row.preset)
  const canToggle = Boolean(normalizeConnectionHost(row.host))
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs sm:px-4">
      <div className="flex min-w-0 flex-1 items-center gap-2.5">
        <Dot tone={CONNECTION_TONE[row.verdict]} hint={connectionVerdictHint(row.verdict)} aria-label={verdictText} />
        <span className="w-16 shrink-0 font-mono text-2xs text-muted-foreground tabular-nums">
          {connectionClock(row.at)}
        </span>
        <span className="min-w-0 truncate font-mono text-foreground">
          <VisibleText text={connectionHostName(row)} />
        </span>
        {count > 1 ? (
          <Hint text={t('The same connection, this many times in a row')}>
            <span className="shrink-0 text-muted-foreground tabular-nums">×{count}</span>
          </Hint>
        ) : null}
        {row.preset ? (
          <Badge variant="secondary" size="sm"><VisibleText text={row.preset} /></Badge>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        <span className="text-muted-foreground tabular-nums">
          <VisibleText text={detail} />
        </span>
        <Badge variant={VERDICT_BADGE[row.verdict]} size="sm">{verdictText}</Badge>
        {canToggle ? (
          <Hint wrap text={blockHint(blocked)}>
          <Button size="micro" variant="outline" disabled={anyBusy} onClick={onToggleBlock}>
            {busy ? <Spinner size="xs" /> : null}
            {blocked ? t('Unblock') : t('Block')}
          </Button>
          </Hint>
        ) : null}
      </div>
    </div>
  )
}
