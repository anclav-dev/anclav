/* «Agent access» in the Network view (ADR 0022): whether the saved exit lets
   the installed agents reach their APIs and sign-in pages, asked of the exit
   itself (only its handshake, nothing sent to the host). Shows 5 rows per page
   inline with a compact Geist pagination bar and opens a full-workspace
   filtered view from «View all» or the summary row. */
import { useState } from 'react'
import { ArrowUpRightIcon, BotIcon, CheckIcon, ChevronRightIcon, ServerIcon, TriangleAlertIcon } from 'lucide-react'

import { CoreError, type ExitReach, type ProfileDetail, type ReachHost } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clampPage, INLINE_PAGE_SIZE, slicePage } from '~/shared/lib/pagination'
import { Button, InlineButton } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { HarnessIcon } from '~/shared/ui/harness-icon'
import { ListRowButton } from '~/shared/ui/list-row'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { SummaryRow } from '~/shared/ui/summary-row'
import { VisibleText } from '~/shared/ui/visible-text'

import { reachHostName } from './network-views-model'
import { reachReason, reachSummary } from './reach-words'
import { useExitReach } from './useExitReach'

/** About as many hosts as one or two agents need. */
const SKELETON_ROWS = 4

export function AgentAccessSection({ profile, onOpenAll }: {
  profile: ProfileDetail
  onOpenAll?: () => void
}) {
  const { reach, again } = useExitReach(profile.id)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)
  const [page, setPage] = useState(1)

  if (prevProfileId !== profile.id) {
    setPrevProfileId(profile.id)
    setPage(1)
  }

  const checking = reach === undefined || reach?.state === 'checking'
  const hosts = reach?.state === 'checked' ? (reach.hosts ?? []) : []
  const sliced = slicePage(hosts, page, INLINE_PAGE_SIZE)
  if (hosts.length > 0 && page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection
      title={t('Agent access')}
      icon={<BotIcon aria-hidden />}
      headerAction={
        <div className="flex items-center gap-1.5">
          {onOpenAll ? (
            <Button size="xs" variant="ghost" onClick={onOpenAll}>
              {t('View all')}
              <ArrowUpRightIcon aria-hidden />
            </Button>
          ) : null}
          <Button size="xs" variant="outline" disabled={checking} onClick={again}>
            {checking ? <Spinner /> : null}
            {t('Check now')}
          </Button>
        </div>
      }
    >
      <Body
        reach={reach}
        profile={profile}
        sliced={sliced}
        totalHosts={hosts.length}
        onOpenAll={onOpenAll}
        onPage={next => setPage(clampPage(next, sliced.totalPages))}
      />
    </SettingsSection>
  )
}

/** Shared non-list states (checking, unchecked, no exit, tunnel, remote, failed, no agents). */
export function AgentAccessNotice({ reach }: { reach: ExitReach | null | undefined }) {
  if (reach === undefined || reach?.state === 'checking') {
    return (
      <SettingsRowsSkeleton rows={SKELETON_ROWS} description={false} control="button" label={t('Asking the exit')} />
    )
  }
  const note = (title: string, hint?: string) => <SettingsRow title={title} icon={<BotIcon />} description={hint} />
  if (reach === null) return note(t('Not checked yet'), t('Checked when the exit is saved and when the machine starts.'))
  switch (reach.state) {
    case 'noExit': return note(t('Offline'), t('Nothing leaves the machine.'))
    case 'tunnel': return note(t('WireGuard tunnel'), t('It carries any address: nothing to ask by name.'))
    case 'tor': return note(t('Tor network'), t('Traffic routes through Tor when the machine runs.'))
    case 'elsewhere': return note(t('On a server'), t('Its exit is not asked from this computer.'))
    case 'failed': return (
      <SettingsRow
        title={t('Not checked')}
        icon={<BotIcon />}
        status={<FailureNote error={reach.error ? new CoreError(reach.error) : t('Failed')} />}
      />
    )
    case 'checked': return note(t('No agents installed'))
  }
}

function Body({ reach, profile, sliced, totalHosts, onOpenAll, onPage }: {
  reach: ExitReach | null | undefined
  profile: ProfileDetail
  sliced: ReturnType<typeof slicePage<ReachHost>>
  totalHosts: number
  onOpenAll?: () => void
  onPage: (page: number) => void
}) {
  if (reach?.state !== 'checked' || totalHosts === 0) {
    return <AgentAccessNotice reach={reach} />
  }
  const summary = reachSummary(reach)
  const hint = t('Only the exit is asked to connect; nothing is sent to the hosts.')
  return (
    <>
      {onOpenAll ? (
        <ListRowButton
          flush
          size="nav"
          leading={<BotIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={<span className="font-medium text-foreground">{t('Last check')}</span>}
          note={summary ? <span className="tabular-nums">{summary}</span> : null}
          description={hint}
          trailing={<ChevronRightIcon aria-hidden className="size-4 text-muted-foreground" />}
          onClick={onOpenAll}
        />
      ) : (
        <SummaryRow icon={<BotIcon />} title={t('Last check')} summary={summary} hint={hint} />
      )}
      <PaginatedBody
        divided
        active={sliced.totalPages > 1}
        isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
        page={sliced.page}
        resetKey={profile.id}
      >
        {sliced.items.map(h => <HostRow key={`${h.host}:${h.port}`} h={h} exit={profile.exitView.kind} />)}
      </PaginatedBody>
      <PaginationBar
        page={sliced.page}
        totalPages={sliced.totalPages}
        from={sliced.from}
        to={sliced.to}
        total={totalHosts}
        label={t('Agent access pages')}
        onPage={onPage}
      />
    </>
  )
}

function HostRow({ h, exit }: { h: ReachHost; exit: ProfileDetail['exitView']['kind'] }) {
  const reason = reachReason(h, exit)
  const name = reachHostName(h)
  const icon = h.harnesses[0]
    ? <HarnessIcon id={h.harnesses[0]} title={h.harnesses[0]} />
    : <ServerIcon />
  return (
    <SettingsRow
      title={<span className="font-mono text-xs"><VisibleText text={name} /></span>}
      icon={icon}
      control={reason === null
        ? <CheckIcon aria-label={t('Reachable')} className="size-3.5 text-muted-foreground" />
        : (
          <span className="flex items-center gap-1.5 text-xs text-warning-foreground">
            <TriangleAlertIcon aria-hidden className="size-3.5" />
            <VisibleText text={reason} />
            {h.detail ? (
              <InlineButton tone="muted" onClick={() => { void navigator.clipboard.writeText(`${name}: ${h.detail}`) }}>
                {t('Copy details')}
              </InlineButton>
            ) : null}
          </span>
        )}
    />
  )
}
