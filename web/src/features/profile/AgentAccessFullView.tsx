/* Full-workspace «Agent access» view inside the profile Network section:
   clean «← Back» header with «Check now», search by host/detail, status filter
   pills with live counts, provider filter when multiple harnesses are checked,
   structured host list with badges, and 20-row Geist pagination. */
import { useState } from 'react'
import { ArrowLeftIcon, BotIcon, ServerIcon } from 'lucide-react'

import type { ExitKind, ProfileDetail, ReachHost } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clampPage, FULL_PAGE_SIZE, slicePage } from '~/shared/lib/pagination'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { HarnessIcon } from '~/shared/ui/harness-icon'
import { SearchInput } from '~/shared/ui/input-group'
import { OptionSelect } from '~/shared/ui/option-select'
import { PaginationBar } from '~/shared/ui/pagination'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { SummaryRow } from '~/shared/ui/summary-row'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { AgentAccessNotice } from './AgentAccessSection'
import {
  ALL_PROVIDERS, filterReachHosts, harnessLabel, reachCounts, reachHostName, reachProviders,
  type ReachStatusFilter,
} from './network-views-model'
import { reachReason, reachSummary } from './reach-words'
import { useExitReach } from './useExitReach'

const STATUS_OPTIONS: readonly ReachStatusFilter[] = ['all', 'reachable', 'unreachable']

export function AgentAccessFullView({ profile, onBack }: {
  profile: ProfileDetail
  onBack: () => void
}) {
  const { reach, again } = useExitReach(profile.id)
  const [query, setQuery] = useState('')
  const [status, setStatus] = useState<ReachStatusFilter>('all')
  const [provider, setProvider] = useState(ALL_PROVIDERS)
  const [page, setPage] = useState(1)

  const checking = reach === undefined || reach?.state === 'checking'
  const hosts = reach?.state === 'checked' ? (reach.hosts ?? []) : []
  const providers = reachProviders(hosts)
  const effectiveProvider = provider === ALL_PROVIDERS || providers.some(p => p.id === provider)
    ? provider
    : ALL_PROVIDERS
  const counts = reachCounts(hosts)
  const filtered = filterReachHosts(hosts, {
    query,
    status,
    provider: effectiveProvider,
    exit: profile.exitView.kind,
  })
  const sliced = slicePage(filtered, page, FULL_PAGE_SIZE)
  if (filtered.length > 0 && page !== sliced.page) {
    setPage(sliced.page)
  }

  const resetFilters = () => {
    setQuery('')
    setStatus('all')
    setProvider(ALL_PROVIDERS)
    setPage(1)
  }

  return (
    <div className="flex flex-col gap-6">
      <div className="flex items-center justify-between gap-3 border-b border-border/60 pb-3">
        <div className="flex min-w-0 items-center gap-2">
          <Button size="xs" variant="ghost" onClick={onBack}>
            <ArrowLeftIcon aria-hidden />
            {t('Back')}
          </Button>
          <span aria-hidden className="text-muted-foreground">/</span>
          <BotIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          <h2 className="truncate text-sm font-medium text-foreground">{t('Agent access')}</h2>
        </div>
        <Button size="xs" variant="outline" disabled={checking} onClick={again}>
          {checking ? <Spinner /> : null}
          {t('Check now')}
        </Button>
      </div>

      <SettingsSection>
        {reach?.state !== 'checked' || hosts.length === 0 ? (
          <AgentAccessNotice reach={reach} />
        ) : (
          <>
            <SummaryRow
              icon={<BotIcon />}
              title={t('Last check')}
              summary={reachSummary(reach)}
              hint={t('Only the exit is asked to connect; nothing is sent to the hosts.')}
            />
            <AgentAccessFilters
              query={query}
              status={status}
              provider={effectiveProvider}
              providers={providers}
              counts={counts}
              onQuery={next => { setQuery(next); setPage(1) }}
              onStatus={next => { setStatus(next); setPage(1) }}
              onProvider={next => { setProvider(next); setPage(1) }}
            />
            {filtered.length === 0 ? (
              <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-3 text-xs text-muted-foreground sm:px-4">
                <span>{t('No hosts match the current filters.')}</span>
                <Button size="xs" variant="outline" onClick={resetFilters}>
                  {t('Reset filters')}
                </Button>
              </div>
            ) : (
              <div>
                {sliced.items.map(h => (
                  <FullHostRow key={`${h.host}:${h.port}`} h={h} exit={profile.exitView.kind} />
                ))}
              </div>
            )}
            <PaginationBar
              page={sliced.page}
              totalPages={sliced.totalPages}
              from={sliced.from}
              to={sliced.to}
              total={filtered.length}
              label={t('Agent access pages')}
              onPage={next => setPage(clampPage(next, sliced.totalPages))}
            />
          </>
        )}
      </SettingsSection>
    </div>
  )
}

function AgentAccessFilters({
  query, status, provider, providers, counts, onQuery, onStatus, onProvider,
}: {
  query: string
  status: ReachStatusFilter
  provider: string
  providers: { id: string; label: string }[]
  counts: { all: number; reachable: number; unreachable: number }
  onQuery: (next: string) => void
  onStatus: (next: ReachStatusFilter) => void
  onProvider: (next: string) => void
}) {
  return (
    <div className="flex flex-wrap items-center gap-2 px-3 py-2.5 sm:px-4">
      <SearchInput
        className="min-w-44 flex-1"
        placeholder={t('Filter by host or detail…')}
        value={query}
        onChange={e => onQuery(e.target.value)}
        aria-label={t('Filter hosts')}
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
        <Toggle value="reachable">
          <span>{t('Reachable')}</span>
          <span className="text-2xs text-muted-foreground tabular-nums">{counts.reachable}</span>
        </Toggle>
        <Toggle value="unreachable">
          <span>{t('Unreachable')}</span>
          <span className="text-2xs text-muted-foreground tabular-nums">{counts.unreachable}</span>
        </Toggle>
      </ToggleGroup>
      {providers.length > 1 ? (
        <OptionSelect
          className="w-auto min-w-36"
          label={t('Provider')}
          value={provider}
          onChange={onProvider}
          options={[
            { value: ALL_PROVIDERS, label: t('All providers') },
            ...providers.map(p => ({ value: p.id, label: p.label })),
          ]}
        />
      ) : null}
    </div>
  )
}

function FullHostRow({ h, exit }: { h: ReachHost; exit: ExitKind }) {
  const reason = reachReason(h, exit)
  const name = reachHostName(h)
  const icon = h.harnesses[0]
    ? <HarnessIcon id={h.harnesses[0]} title={harnessLabel(h.harnesses[0])} />
    : <ServerIcon aria-hidden className="size-4 text-muted-foreground" />
  const meta = [...h.harnesses.map(harnessLabel), ...h.endpoints].join(' · ')
  return (
    <div className="flex flex-col gap-1 px-3 py-2.5 transition-colors duration-press any-hover:hover:bg-accent/60 sm:px-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span aria-hidden className="flex w-4 shrink-0 justify-center text-muted-foreground [&_svg]:size-4">
            {icon}
          </span>
          <span className="min-w-0 truncate font-mono text-xs text-foreground">
            <VisibleText text={name} />
          </span>
          {meta ? (
            <span className="truncate text-2xs text-muted-foreground">
              <VisibleText text={meta} />
            </span>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {reason === null ? (
            <Badge variant="success" size="sm">{t('Reachable')}</Badge>
          ) : (
            <Badge variant="warning" size="sm"><VisibleText text={reason} /></Badge>
          )}
          {h.detail ? (
            <InlineButton tone="muted" onClick={() => { void navigator.clipboard.writeText(`${name}: ${h.detail}`) }}>
              {t('Copy details')}
            </InlineButton>
          ) : null}
        </div>
      </div>
      {h.detail ? (
        <p className="ps-6 font-mono text-2xs break-words text-muted-foreground">
          <VisibleText text={h.detail} />
        </p>
      ) : null}
    </div>
  )
}
