import { BoxIcon, ChevronRightIcon, CircleAlertIcon, PlusIcon } from 'lucide-react'
import { useState } from 'react'

import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ListRow, ListRowButton } from '~/shared/ui/list-row'
import { TimeChart } from '~/shared/ui/time-chart'
import { Panel, PanelHeader } from '~/shared/ui/panel'
import { SidebarHeaderIconButton, SidebarListHeader, SidebarMenuButton } from '~/shared/ui/sidebar'
import { SecretText } from '~/shared/ui/secret-text'
import { RowsSkeleton, SettingsGroupSkeleton, Skeleton, StatStripSkeleton } from '~/shared/ui/skeleton'
import { SortHead } from '~/shared/ui/sort-head'
import { Spinner } from '~/shared/ui/spinner'

import { Section, Specimen } from './Specimen'

const BADGE_VARIANTS = ['default', 'secondary', 'outline', 'quiet', 'info', 'success', 'warning', 'error'] as const

export function BadgesSection() {
  return (
    <Section title="Badge and Dot">
      {(['default', 'sm', 'control'] as const).map(size => (
        <Specimen key={size} label={size}>
          {BADGE_VARIANTS.map(variant => (
            <Badge key={variant} size={size} variant={variant}>
              {variant}
            </Badge>
          ))}
        </Specimen>
      ))}
      <Specimen label="hidden value">
        <SecretText text="203.0.113.7" showLabel="Show the value" />
      </Specimen>
      <Specimen label="dot">
        <Dot tone="ok" /> <span className="text-xs">Works</span>
        <Dot tone="off" /> <span className="text-xs">Off</span>
        <Dot tone="attention" /> <span className="text-xs">Needs attention</span>
        <Dot tone="broken" /> <span className="text-xs">Broken</span>
        <Dot tone="active" /> <span className="text-xs">In use</span>
      </Specimen>
    </Section>
  )
}

export function LoadingSection() {
  return (
    <Section title="Loading">
      <Specimen label="spinner">
        <Spinner size="xs" />
        <Spinner size="sm" />
        <Spinner size="md" />
        <Spinner size="lg" tone="muted" />
      </Specimen>
      <Specimen label="skeleton">
        <Skeleton className="h-2.5 w-24" />
        <Skeleton shape="control" className="h-7 w-20" />
        <Skeleton shape="round" className="size-4" />
      </Specimen>
      <Specimen label="rows">
        <RowsSkeleton rows={3} className="w-60" />
      </Specimen>
      <Specimen label="stat strip">
        <StatStripSkeleton cols={3} className="w-full max-w-xl" />
      </Specimen>
      <Specimen label="settings group">
        <SettingsGroupSkeleton rows={2} title description control="select" className="w-full max-w-xl" />
      </Specimen>
    </Section>
  )
}

export function RowsSection() {
  const [picked, setPicked] = useState('b')
  return (
    <Section title="List rows">
      <Specimen label="picker">
        <div role="listbox" aria-label="Example picker" className="flex w-72 flex-col">
          <ListRow label="Profile A" note="Running" selected={picked === 'a'} onSelect={() => setPicked('a')} />
          <ListRow label="Profile B" description="arm64 · 4 cores · 8 GB" selected={picked === 'b'} onSelect={() => setPicked('b')} />
          <ListRow label="Profile C" disabled note="Broken" />
        </div>
      </Specimen>
      <Specimen label="dense / nav">
        <div className="flex w-72 flex-col">
          <ListRowButton size="dense" label="Dense row" leading={<BoxIcon aria-hidden className="size-3.5" />} />
          <ListRowButton size="nav" label="Nav row" leading={<BoxIcon aria-hidden className="size-4" />} />
          <ListRowButton
            label="Opens something"
            trailing={<ChevronRightIcon aria-hidden className="size-4 text-muted-foreground" />}
          />
          <ListRowButton label="Disabled" disabled />
        </div>
      </Specimen>
      <Specimen label="sidebar">
        <div data-app-sidebar className="flex w-60 flex-col rounded-lg bg-sidebar p-2">
          <SidebarListHeader title="List" count={3} actions={
            <SidebarHeaderIconButton label="Add">
              <PlusIcon />
            </SidebarHeaderIconButton>
          } />
          <SidebarMenuButton isActive>
            <BoxIcon aria-hidden />
            <span>Selected</span>
          </SidebarMenuButton>
          <SidebarMenuButton>
            <BoxIcon aria-hidden />
            <span>Idle</span>
          </SidebarMenuButton>
          <SidebarMenuButton disabled>
            <BoxIcon aria-hidden />
            <span>Disabled</span>
          </SidebarMenuButton>
        </div>
      </Specimen>
    </Section>
  )
}

/** The reference card of docs/DESIGN.md §13: one card per kind, rows split by
 *  hairlines, a dot on the icon, a quiet one-line summary. */
export function PanelSection() {
  return (
    <Section title="Panel">
      <Panel flush className="w-full max-w-xl bg-background">
        <div className="px-4 pt-3">
          <PanelHeader
            title="Things"
            actions={
              <Button size="xs" variant="outline">
                Add thing
              </Button>
            }
          />
        </div>
        <ListRowButton
          flush
          leading={<StatusIcon tone="ok" />}
          label={<span className="font-medium">First</span>}
          note="Works · 4 cores · 8 GB"
          trailing={<ChevronRightIcon aria-hidden className="size-4 text-muted-foreground" />}
        />
        <Divider />
        {/* A row with its one action: the action stands beside the row's
            button, never inside it (a button may not hold a button). */}
        <div className="flex items-center pe-4">
          <ListRowButton
            flush
            leading={<StatusIcon tone="attention" />}
            label={<span className="font-medium">Second</span>}
            note="Needs attention · disk almost full"
            className="flex-1"
          />
          <Button size="xs" variant="outline">
            Fix
          </Button>
        </div>
        <Divider />
        <ListRowButton
          flush
          leading={<CircleAlertIcon aria-hidden className="size-4 text-destructive" />}
          label={<span className="font-medium">Third</span>}
          note="Broken · failed to start"
        />
      </Panel>
    </Section>
  )
}

function Divider() {
  return <div role="separator" className="border-t border-border/60" />
}

function StatusIcon({ tone }: { tone: 'ok' | 'attention' }) {
  return (
    <span className="relative flex">
      <BoxIcon aria-hidden className="size-4 text-muted-foreground" />
      <Dot tone={tone} className="absolute -right-0.5 -bottom-0.5" />
    </span>
  )
}

const LIVE = [0.12, 0.3, 0.22, 0.48, 0.35, 0.6, 0.41, 0.18, 0.05, 0, 0.27, 0.52].map((share, i) => ({ seq: i, share }))
/** A fixed moment, so the gallery draws the same every time. */
const TIMED_NOW = 1_700_000_300_000
const TIMED = Array.from({ length: 240 }, (_, i) => ({ at: TIMED_NOW - (240 - i) * 1000, value: LIVE[i % LIVE.length].share }))

export function LiveSection() {
  const [sort, setSort] = useState<{ key: string; direction: 'asc' | 'desc' }>({ key: 'cpu', direction: 'desc' })
  const head = (key: string, label: string, end = false) => (
    <SortHead label={label} active={sort.key === key} direction={sort.direction} align={end ? 'end' : 'start'}
      onSort={() => setSort(s => ({ key, direction: s.key === key && s.direction === 'desc' ? 'asc' : 'desc' }))} />
  )
  return (
    <Section title="Live charts and sort heads">
      <Specimen label="time chart (last 5 minutes, max per column)">
        <TimeChart points={TIMED} now={TIMED_NOW} label="Processor over the last 5 minutes" className="w-60" />
      </Specimen>
      <Specimen label="time chart, nothing yet">
        <TimeChart points={[]} now={TIMED_NOW} label="Nothing yet" className="w-60" />
      </Specimen>
      <Specimen label="sort heads">
        <div className="grid w-80 grid-cols-3 gap-3">
          {head('name', 'Name')}
          {head('cpu', 'CPU', true)}
          {head('memory', 'Memory', true)}
        </div>
      </Specimen>
    </Section>
  )
}
