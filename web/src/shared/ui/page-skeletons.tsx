/* Composite page, workspace, and multi-block preloaders aligned 1-to-1 with
   their real rendered layouts (`ControlHub`, `OverviewMachines`, `SettingsPage`,
   `FilesWorkspace`, `BrowserWorkspace`, `TerminalDrawer`, `ProcessWindow`,
   `SessionTransferPage`, `BrowserSection`, `TerminalSections`). */
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { readStored, STORAGE_KEYS } from '~/shared/storage'

import {
  RowsSkeleton, SettingsGroupSkeleton, Skeleton, skeletonStatusProps, StatStripSkeleton, TableRowsSkeleton,
} from './skeleton'
import { BrowserCanvasSkeleton, CodeLinesSkeleton, TerminalLinesSkeleton } from './surface-skeletons'

const MACHINE_NAME_WIDTHS = ['w-32', 'w-24', 'w-40', 'w-28'] as const

/** Matches `ControlHub`: scrollable wrapper + collapsible Resources header +
 *  3-col StatStrip, Browser B3 row card, Projects list card, and Connected
 *  modules card — omitting each block's body skeleton when remembered collapsed. */
export function ProfilePageSkeleton({ label = t('Loading the profile') }: { label?: string }) {
  const metricsCollapsed = readStored(STORAGE_KEYS.profileMetricsCollapsed) === '1'
  const browserCollapsed = readStored(STORAGE_KEYS.profileBrowserCollapsed) === '1'
  const projectsCollapsed = readStored(STORAGE_KEYS.profileProjectsCollapsed) === '1'
  const modulesCollapsed = readStored(STORAGE_KEYS.profileModulesCollapsed) === '1'
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="profile-page-skeleton"
      className="min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-gutter:stable]"
    >
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-8 py-6 narrow:px-4">
        <div data-skeleton-section="resources" className="flex flex-col gap-2">
          <div className="flex min-h-6 items-center justify-between gap-2">
            <Skeleton className="h-3.5 w-24" />
            <Skeleton className="h-3.5 w-16" />
          </div>
          {metricsCollapsed ? null : <StatStripSkeleton cols={3} decorative />}
        </div>
        <div data-skeleton-section="browser" className="flex flex-col gap-2">
          <div className="flex min-h-6 items-center px-0.5">
            <Skeleton className="h-3.5 w-20" />
          </div>
          {browserCollapsed ? null : (
            <div data-skeleton-body="browser" className="rounded-2xl stage-panel px-4 py-3.5">
              <div className="flex min-h-7 items-center gap-2.5">
                <Skeleton shape="round" className="size-2 shrink-0" />
                <Skeleton className="h-3 w-36" />
                <span className="flex-1" />
                <div className="flex items-center gap-1">
                  <Skeleton shape="control" className="size-6" />
                  <Skeleton shape="control" className="size-6" />
                  <Skeleton shape="control" className="size-6" />
                  <Skeleton shape="control" className="size-6" />
                </div>
                <span aria-hidden className="mx-1 h-4 w-px bg-border" />
                <Skeleton shape="control" className="h-7 w-20" />
              </div>
            </div>
          )}
        </div>
        {projectsCollapsed ? (
          <div data-skeleton-section="projects" className="flex min-h-6 items-center justify-between gap-4 px-0.5">
            <Skeleton className="h-3.5 w-28" />
            <Skeleton shape="control" className="h-6 w-24" />
          </div>
        ) : (
          <div data-skeleton-section="projects">
            <SettingsGroupSkeleton rows={2} title headerAction description control="actions" decorative />
          </div>
        )}
        {modulesCollapsed ? (
          <div data-skeleton-section="modules" className="flex min-h-6 items-center justify-between gap-4 px-0.5">
            <Skeleton className="h-3.5 w-28" />
            <Skeleton shape="control" className="h-6 w-24" />
          </div>
        ) : (
          <div data-skeleton-section="modules">
            <SettingsGroupSkeleton rows={3} title headerAction description={false} control="none" decorative />
          </div>
        )}
      </div>
    </div>
  )
}

/** Matches `OverviewMachineRow` rows inside `OverviewMachines` (`Panel flush`). */
export function MachineRowsSkeleton({
  rows = 3,
  label = t('Loading profiles'),
}: {
  rows?: number
  label?: string
}) {
  return (
    <div {...skeletonStatusProps(label)} data-slot="rows-skeleton" className="stage-panel-divided">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="flex min-h-11 items-center gap-4 px-4 py-2">
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <Skeleton className="size-4 shrink-0" />
            <Skeleton className={cn('h-3.5', MACHINE_NAME_WIDTHS[i % MACHINE_NAME_WIDTHS.length])} />
          </div>
          <div className="flex shrink-0 items-center gap-4">
            <Skeleton className="h-3 w-32 narrow:w-20" />
            <Skeleton className="h-3.5 w-12" />
            <div className="flex items-center gap-1">
              <Skeleton shape="control" className="size-6" />
              <Skeleton shape="control" className="size-6" />
            </div>
          </div>
        </div>
      ))}
    </div>
  )
}

/** Matches `SettingsPage`: left `SettingsSidebarNav` (with macOS traffic-light
 *  spacer and narrow icon-only rail) + top breadcrumb bar + `max-w-3xl` cards. */
export function SettingsPageSkeleton({ label = t('Loading the settings') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="settings-page-skeleton"
      className="relative flex min-h-0 min-w-0 flex-1"
    >
      <div className="flex h-full max-h-full w-60 shrink-0 flex-col overflow-hidden border-r border-border/60 narrow:w-14">
        <div data-settings-nav-drag aria-hidden className="hidden h-(--workspace-topbar-height) shrink-0 border-b border-border/60" />
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-hidden px-3 py-2 narrow:px-1.5">
          <Skeleton shape="control" className="h-8 w-full narrow:hidden" />
          <div className="hidden h-8 items-center justify-center narrow:flex">
            <Skeleton className="size-4" />
          </div>
          <div className="space-y-1">
            <Skeleton className="ms-2 h-2.5 w-14 narrow:hidden" />
            <RowsSkeleton rows={4} decorative narrowIconOnly />
          </div>
          <div className="space-y-1">
            <Skeleton className="ms-2 h-2.5 w-16 narrow:hidden" />
            <RowsSkeleton rows={4} decorative narrowIconOnly />
          </div>
        </div>
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex h-(--workspace-topbar-height) shrink-0 items-center border-b border-border/60 px-8 narrow:px-4">
          <Skeleton className="h-3.5 w-32" />
        </div>
        <div className="min-h-0 flex-1 overflow-hidden">
          <div className="mx-auto flex w-full max-w-3xl flex-col gap-8 px-8 pt-6 pb-10 narrow:px-4">
            <SettingsGroupSkeleton rows={3} title description control="select" decorative />
            <SettingsGroupSkeleton rows={2} title description control="button" decorative />
          </div>
        </div>
      </div>
    </div>
  )
}

/** Matches `FilesWorkspace`: narrow toggle bar + 256 px left file tree + right tabs & editor. */
export function FilesWorkspaceSkeleton({ label = t('Loading the files') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="files-workspace-skeleton"
      className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-background narrow:flex-col"
    >
      <div className="hidden h-8 shrink-0 items-center border-b border-border/60 bg-background px-2 narrow:flex">
        <Skeleton className="h-3.5 w-20" />
      </div>
      <div className="flex min-h-0 w-64 shrink-0 flex-col border-r border-border/60 p-3 narrow:max-h-56 narrow:w-full narrow:border-r-0 narrow:border-b">
        <RowsSkeleton rows={6} decorative />
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-background px-3">
          <Skeleton className="h-3 w-28" />
          <Skeleton shape="control" className="size-6" />
        </div>
        <CodeLinesSkeleton withHeader={false} lines={6} decorative />
      </div>
    </div>
  )
}

/** Matches `BrowserWorkspace`: 34 px header bar + browser stage canvas. */
export function BrowserWorkspaceSkeleton({ label = t('Starting the browser') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="browser-workspace-skeleton"
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background"
    >
      <div className="flex h-8.5 shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-background px-3">
        <div className="flex items-center gap-1.5">
          <Skeleton className="size-3.5" />
          <Skeleton className="h-3 w-16" />
        </div>
        <div className="flex items-center gap-1">
          <Skeleton shape="control" className="size-6" />
          <Skeleton shape="control" className="size-6" />
        </div>
      </div>
      <BrowserCanvasSkeleton decorative />
    </div>
  )
}

/** Matches `TerminalDrawer`: 34 px tab strip header + prompt/output lines. */
export function TerminalDrawerSkeleton({
  maximized = false,
  label = t('Loading'),
}: {
  maximized?: boolean
  label?: string
}) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="terminal-drawer-skeleton"
      className={cn(
        'flex min-h-0 min-w-0 flex-col bg-background',
        maximized ? 'flex-1' : 'h-64 shrink-0 border-t border-border/60',
      )}
    >
      <div className="flex h-8.5 shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-background px-2">
        <div className="flex items-center gap-2">
          <Skeleton shape="control" className="h-5 w-24" />
          <Skeleton shape="control" className="size-5" />
        </div>
        <div className="flex items-center gap-1">
          <Skeleton shape="control" className="size-5" />
          <Skeleton shape="control" className="size-5" />
          <Skeleton shape="control" className="size-5" />
        </div>
      </div>
      <TerminalLinesSkeleton lines={4} decorative className="min-h-0 flex-1" />
    </div>
  )
}

function ChartCardSkeleton() {
  return (
    <div className="flex flex-col gap-1 rounded-2xl stage-panel p-4">
      <div className="mb-2 flex min-h-6 items-center gap-2">
        <Skeleton className="size-4 shrink-0" />
        <Skeleton className="h-3.5 w-20" />
      </div>
      <Skeleton className="my-1 h-4 w-20" />
      <Skeleton className="my-0.5 h-3 w-40" />
      <div className="mt-3 flex flex-col gap-2">
        <Skeleton className="h-14 w-full" />
        <Skeleton className="h-2.5 w-24" />
      </div>
    </div>
  )
}

/** Matches `ProcessWindow` / `ProcessesView`: optional 2-col `StatCard` charts +
 *  `ProcessMonitor` tabs/search header + tabular process rows. */
export function ProcessMonitorSkeleton({
  withCharts = false,
  label = t('Loading processes'),
}: {
  withCharts?: boolean
  label?: string
}) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="process-monitor-skeleton"
      className="flex flex-col gap-6"
    >
      {withCharts ? (
        <div className="grid gap-4 sm:grid-cols-2">
          <ChartCardSkeleton />
          <ChartCardSkeleton />
        </div>
      ) : null}
      <div className="overflow-hidden rounded-2xl stage-panel">
        <div className="flex h-10 items-center gap-2 border-b border-border/60 px-3">
          <Skeleton shape="control" className="h-6 w-14" />
          <Skeleton shape="control" className="h-6 w-16" />
          <Skeleton shape="control" className="h-6 w-14" />
          <Skeleton shape="control" className="h-6 w-16" />
          <Skeleton shape="control" className="ms-auto h-7 w-40" />
        </div>
        <TableRowsSkeleton rows={8} columns={5} header decorative />
      </div>
    </div>
  )
}

/** Matches `SessionTransferPage`: header + domains checklist card + destination card. */
export function SessionTransferSkeleton({ label = t('Loading session transfer') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="session-transfer-skeleton"
      className="flex flex-col gap-6"
    >
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2">
          <Skeleton className="h-3.5 w-28" />
          <Skeleton className="h-3.5 w-24" />
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <Skeleton className="h-7 w-48" />
          <Skeleton className="h-3 w-40" />
        </div>
        <div className="flex items-center gap-2">
          <Skeleton className="h-3.5 w-44" />
          <Skeleton shape="control" className="h-5 w-16" />
          <Skeleton shape="control" className="h-5 w-16" />
        </div>
      </div>
      <SettingsGroupSkeleton rows={4} title description={false} control="button" decorative />
      <div className="flex items-center justify-between gap-3">
        <Skeleton className="h-3.5 w-24" />
        <Skeleton shape="control" className="h-7 w-56" />
      </div>
      <SettingsGroupSkeleton rows={2} title={false} description control="select" decorative />
    </div>
  )
}

/** Matches `BrowserSection` (`BrowserSettings`): action bar + 3 tabs + 2 grouped cards. */
export function BrowserSettingsSkeleton({ label = t('Loading the settings') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="browser-settings-skeleton"
      className="flex flex-col gap-4"
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-1.5">
          <Skeleton shape="control" className="h-7 w-28" />
          <Skeleton shape="control" className="h-7 w-24" />
        </div>
        <Skeleton shape="control" className="size-7" />
      </div>
      <div className="flex items-center gap-4 border-b border-border/60 pb-2">
        <Skeleton className="h-3.5 w-24" />
        <Skeleton className="h-3.5 w-20" />
        <Skeleton className="h-3.5 w-16" />
      </div>
      <div className="flex flex-col gap-8 pt-2">
        <SettingsGroupSkeleton rows={3} title description={false} control="switch" decorative />
        <SettingsGroupSkeleton rows={3} title description control="button" decorative />
      </div>
    </div>
  )
}

/** Matches `TerminalSettingsSection`: bordered terminal preview frame + settings card. */
export function TerminalSettingsSkeleton({ label = t('Loading the settings') }: { label?: string }) {
  return (
    <div
      {...skeletonStatusProps(label)}
      data-slot="terminal-settings-skeleton"
      className="flex flex-col gap-4"
    >
      <div className="rounded-lg border border-border">
        <TerminalLinesSkeleton lines={4} decorative />
      </div>
      <SettingsGroupSkeleton rows={7} title={false} headerAction description={false} control="select" decorative />
    </div>
  )
}
