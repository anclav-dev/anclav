/* A profile's «Events» at the bottom of its Overview (ADR 0026): what happened
   to its machine, newest first — one line each with a small icon of its kind,
   one sentence (`event-words`) and its time; «More» folds out the details when
   there are any. Shows PAGE_SIZE rows per page with a compact Geist pagination
   bar underneath when more than one page exists. */
import { useState, type ComponentType } from 'react'
import {
  ArchiveIcon, BotIcon, CircleStopIcon, CompassIcon, FileSearchIcon,
  FolderSyncIcon, GlobeIcon, HammerIcon, HistoryIcon, LayersIcon, LogInIcon, LogOutIcon, MemoryStickIcon,
  PlayIcon, RouteIcon, ShieldCheckIcon, TriangleAlertIcon, WrenchIcon,
} from 'lucide-react'

import type { MachineEventKind, MachineEventRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { InlineButton } from '~/shared/ui/button'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { TableRowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { eventTime, eventTone, eventWords, type EventTone } from './event-words'
import { clampPage, PAGE_SIZE, slicePage } from './events-pagination'
import { useMachineEvents } from './useMachineEvents'

/** Every event a profile keeps (the core's bound). */
const ALL_EVENTS = 1000

type Icon = ComponentType<{ className?: string; 'aria-hidden'?: boolean }>

const ICON: Record<MachineEventKind, Icon> = {
  started: PlayIcon,
  stopped: CircleStopIcon,
  restarted: RestartIcon,
  start_failed: TriangleAlertIcon,
  failed: TriangleAlertIcon,
  image_older: LayersIcon,
  image_updated: LayersIcon,
  exit_changed: GlobeIcon,
  exit_down: GlobeIcon,
  exit_back: GlobeIcon,
  reach_changed: RouteIcon,
  browser_installed: CompassIcon,
  browser_removed: CompassIcon,
  browser_opened: CompassIcon,
  browser_failed: CompassIcon,
  harness_installed: BotIcon,
  harness_updated: BotIcon,
  harness_removed: BotIcon,
  harness_failed: BotIcon,
  signed_in: LogInIcon,
  signed_out: LogOutIcon,
  sync_conflict: FolderSyncIcon,
  review_waiting: FileSearchIcon,
  memory_returned: MemoryStickIcon,
  privacy_checked: ShieldCheckIcon,
  host_build_changed: HammerIcon,
  profile_exported: ArchiveIcon,
  profile_imported: ArchiveIcon,
  tool_ran: WrenchIcon,
}

const TONE: Record<EventTone, string> = {
  plain: 'text-muted-foreground',
  warning: 'text-warning',
  destructive: 'text-destructive',
}

export function EventsSection({ profileId }: { profileId: string }) {
  const { rows, now, error } = useMachineEvents(profileId, ALL_EVENTS)
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)

  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }

  const sliced = rows === null ? null : slicePage(rows, page, PAGE_SIZE)
  if (sliced !== null && page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection title={t('Events')} icon={<HistoryIcon />}>
      <PaginatedBody
        divided
        active={(sliced?.totalPages ?? 1) > 1}
        isFullPage={sliced !== null && sliced.items.length === PAGE_SIZE}
        page={sliced?.page}
        resetKey={profileId}
      >
        <EventRows rows={sliced?.items ?? null} offset={sliced?.from ?? 0} now={now} error={error} skeleton={3} />
      </PaginatedBody>
      {sliced !== null ? (
        <PaginationBar
          page={sliced.page}
          totalPages={sliced.totalPages}
          from={sliced.from}
          to={sliced.to}
          total={rows?.length ?? 0}
          label={t('Events pages')}
          onPage={next => setPage(clampPage(next, sliced.totalPages))}
        />
      ) : null}
    </SettingsSection>
  )
}

/** The rows; a skeleton while they come, why when they cannot, a quiet line when there are none. */
function EventRows({ rows, offset, now, error, skeleton }: {
  rows: MachineEventRow[] | null
  offset: number
  now: Date
  error: string | null
  skeleton: number
}) {
  if (error !== null) return <Quiet text={error} />
  if (rows === null) return <TableRowsSkeleton rows={skeleton} columns={2} label={t('Loading events')} />
  if (rows.length === 0) return <Quiet text={t('Nothing has happened yet.')} />
  return rows.map((row, i) => <EventRow key={`${row.at}-${row.kind}-${offset + i}`} event={row} now={now} />)
}

function Quiet({ text }: { text: string }) {
  return <div className="flex min-h-7 items-center px-4 py-1 text-xs text-muted-foreground">{text}</div>
}

function EventRow({ event, now }: { event: MachineEventRow; now: Date }) {
  const [open, setOpen] = useState(false)
  const Icon = ICON[event.kind]
  return (
    <div className="px-4 py-0.5">
      <div className="flex min-h-7 items-center gap-2 text-xs">
        <Icon aria-hidden className={cn('size-3.5 shrink-0', TONE[eventTone(event)])} />
        <span className="min-w-0 flex-1 truncate text-foreground">
          <VisibleText text={eventWords(event)} />
        </span>
        {event.detail ? (
          <InlineButton tone="quiet" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? t('Less') : t('More')}
          </InlineButton>
        ) : null}
        <span className="shrink-0 text-2xs text-muted-foreground tabular-nums">{eventTime(event.at, now)}</span>
      </div>
      {open ? (
        <p className="ps-6 pb-1.5 font-mono text-2xs break-words whitespace-pre-wrap text-muted-foreground">
          <VisibleText text={event.detail ?? ''} />
        </p>
      ) : null}
    </div>
  )
}
