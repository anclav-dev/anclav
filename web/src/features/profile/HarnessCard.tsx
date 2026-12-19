/* One coding harness row in «Providers» (docs/DESIGN.md §13): brand icon +
   status dot, title with compact mono version pill, scannable subtitle,
   right-aligned status pill and 1-click Install/Update. Expanding reveals a
   unified layout across all providers: Access, API keys (`ProviderKeysPanel`),
   Claude endpoint (when applicable), and one compact footer strip combining
   version, telemetry toggle, subtle Remove and «Check for updates». */
import { useState } from 'react'
import { EyeOffIcon, PackageIcon, RouteIcon, ShieldIcon } from 'lucide-react'

import {
  api, type BrowserCap, type DiscoveredHostConfig, type HarnessAccountsView, type HarnessRow, type HarnessesView,
  type InstallProgress, type PermissionMode, type PresetView, type ProfileDetail,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { useProfileSummary } from '~/shared/profiles-store'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { FoldRow } from '~/shared/ui/fold-row'
import { HarnessIcon } from '~/shared/ui/harness-icon'
import { OptionSelect } from '~/shared/ui/option-select'
import { Progress } from '~/shared/ui/progress'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import type { AccountsCheck } from './account-words'
import { HarnessAccess } from './HarnessAccess'
import { HarnessUpdateCheck } from './HarnessUpdateCheck'
import { ProviderKeysPanel } from './ProviderKeysPanel'
import type { Work } from './providers-work'
import {
  extraCredentialVars, extraEndpoints, installLine, keysOf, toolAction, toolStatusBadge, toolSubtitle, toolTone,
  versionLine, type ToolRow,
} from './tool-rows'
import { Hint } from '~/shared/ui/hint'

export function HarnessCard({
  row, view, work, profileId, browserCap, accounts, onAccounts, onRetryAccounts, onSignIn, onNetwork, onSessions,
  onProfileChange, onRestart, detectedHostConfigs = [], closed,
}: {
  row: ToolRow
  view: HarnessesView
  work: Work
  profileId: string
  browserCap: BrowserCap
  accounts: AccountsCheck
  onAccounts: (accounts: HarnessAccountsView) => void
  onRetryAccounts: () => void
  onSignIn: (login: string) => void
  onNetwork?: () => void
  /** Shows the machine's sessions: the way out while the agent runs. */
  onSessions?: () => void
  onProfileChange?: (p: ProfileDetail) => void
  onRestart?: () => void
  /** Unimported local host configs silently discovered for this harness. */
  detectedHostConfigs?: readonly DiscoveredHostConfig[]
  /** A host it needs that the exit did not let through at the last check. */
  closed?: string
}) {
  const [open, setOpen] = useState(false)
  const h = row.harness
  const needed = toolAction(h)
  const progress = useProfileSummary(profileId)?.install
  const installing = progress?.package === h.id ? progress : null
  const isRunningThis = work.busy === `${h.id}:install` || work.busy === `${h.id}:remove`
  const isQueuedInstall = work.queued?.some(q => q.id === h.id && q.action === 'install') ?? false
  const isQueuedRemove = work.queued?.some(q => q.id === h.id && q.action === 'remove') ?? false
  const isQueued = isQueuedInstall || isQueuedRemove
  const statusBadge = toolStatusBadge(h, view.providers, accounts, view)
  const providerKeys = keysOf(h, view.providers)
  const extraVars = extraCredentialVars(h, view)
  const extraEps = extraEndpoints(h, view)
  const subtitle = toolSubtitle(row, view.providers, accounts, view)

  const summary = installing ? <InstallLine progress={installing} />
    : closed ? <ClosedLine host={closed} onNetwork={onNetwork} />
      : subtitle ? <VisibleText text={subtitle} /> : null

  return (
    <FoldRow
      open={open}
      onOpenChange={setOpen}
      tone={closed ? 'attention' : toolTone(row, view.providers, accounts, view)}
      toneHint={(closed ? 'attention' : toolTone(row, view.providers, accounts, view)) === 'ok' ? t('Ready to work')
        : t('Needs a key, a sign-in or an update, or the exit blocks its sites')}
      title={row.title}
      badge={h.installed ? (
        <Badge size="sm" variant="quiet" className="font-mono tabular-nums">
          <VisibleText text={h.installed} />
        </Badge>
      ) : null}
      icon={<HarnessIcon id={row.id} title={row.title} />}
      summary={summary}
      meta={!installing ? (
        isQueued
          ? <Hint text={t('Waits for the install in progress to finish')}><Badge size="sm" variant="quiet">{t('Queued')}</Badge></Hint>
          : <Badge size="sm" variant={statusBadge.variant}>{statusBadge.label}</Badge>
      ) : null}
      actions={needed ? (
        <Button size="xs" variant="outline" disabled={isRunningThis || isQueued}
          onClick={() => {
            setOpen(true)
            work.harness(h, 'install')
          }}>
          {work.busy === `${h.id}:install` ? <Spinner /> : null}
          {isQueuedInstall ? t('Queued') : needed}
        </Button>
      ) : null}>
      <SettingsGroup variant="fold">
        {h.installed && (h.providers.length > 0 || h.signsIn) ? (
          <HarnessAccess h={h} work={work} profileId={profileId} browserCap={browserCap} accounts={accounts}
            onAccounts={onAccounts} onRetryAccounts={onRetryAccounts} onSignIn={onSignIn}
            onProfileChange={onProfileChange} onRestart={onRestart} onSessions={onSessions} />
        ) : null}
        {h.installed && (!h.signsIn || extraVars.length > 0 || detectedHostConfigs.length > 0) ? (
          <ProviderKeysPanel
            harnessId={h.id}
            profileId={profileId}
            providers={h.signsIn ? [] : providerKeys}
            extraVars={extraVars}
            extraEndpoints={h.signsIn ? [] : extraEps}
            detectedHostConfigs={detectedHostConfigs}
            work={work}
          />
        ) : null}
        {h.id === 'claude-code' && h.installed && !h.signsIn ? (
          <ClaudeEndpoint view={view} work={work} profileId={profileId} />
        ) : null}
        <HarnessPermissionsRow h={h} work={work} profileId={profileId} />
        <HarnessFooterBar h={h} title={row.title} preset={row.preset} work={work} profileId={profileId}
          isRunningThis={isRunningThis} isQueuedRemove={isQueuedRemove} isQueued={isQueued} />
      </SettingsGroup>
    </FoldRow>
  )
}

const PERMISSION_MODES: readonly PermissionMode[] = ['ask', 'auto', 'full-access']

function permissionModeDescription(mode: PermissionMode): string {
  switch (mode) {
    case 'ask':
      return t('Asks before editing files, running shell commands, or fetching URLs (default).')
    case 'auto':
      return t('Edits files and runs project commands automatically inside this VM; still asks outside the project.')
    case 'full-access':
      return t('Runs fully autonomously without prompts. Confined strictly to this isolated VM.')
  }
}

/** 3-way default permission mode inside this profile's isolated VM. */
function HarnessPermissionsRow({ h, work, profileId }: { h: HarnessRow; work: Work; profileId: string }) {
  const part = `${h.id}:permissions`
  const stopped = useProfileSummary(profileId)?.state === 'stopped'
  return (
    <SettingsRow title={t('Permissions')} icon={<ShieldIcon />}
      description={
        stopped && h.installed ? (
          <span className="flex flex-col gap-1">
            <span>{permissionModeDescription(h.permissionMode)}</span>
            <span className="text-xs text-muted-foreground">
              {t('Machine is stopped: changes apply on next start.')}
            </span>
          </span>
        ) : permissionModeDescription(h.permissionMode)
      }
      status={work.failed(part)}
      control={
        <ToggleGroup aria-label={t('Permissions of {tool}', { tool: h.title })} value={[h.permissionMode]}
          onValueChange={next => {
            const picked = PERMISSION_MODES.find(m => next.includes(m) && m !== h.permissionMode)
            if (picked) {
              void work.change(part, () => api.setHarnessPermissionMode(profileId, h.id, picked))
            }
          }}>
          <Hint text={t('Asks before it edits files, runs commands or opens links')}>
            <Toggle value="ask" disabled={work.busy !== null}>{t('Ask')}</Toggle>
          </Hint>
          <Hint text={t('Works on its own inside the project, asks outside it')}>
            <Toggle value="auto" disabled={work.busy !== null}>{t('Auto')}</Toggle>
          </Hint>
          <Hint text={t('Never asks; still kept inside this machine')}>
            <Toggle value="full-access" disabled={work.busy !== null}>{t('Full Access')}</Toggle>
          </Hint>
        </ToggleGroup>
      } />
  )
}

/** Compact bottom strip inside every expanded harness: version on the left,
 *  no-telemetry switch and subtle destructive-hover Remove on the right. */
function HarnessFooterBar({ h, title, preset, work, profileId, isRunningThis, isQueuedRemove, isQueued }: {
  h: HarnessRow
  title: string
  preset?: PresetView
  work: Work
  profileId: string
  isRunningThis: boolean
  isQueuedRemove: boolean
  isQueued: boolean
}) {
  const versionFailure = work.failed(`${h.id}:version`)
  const telemetryFailure = preset ? work.failed(`${preset.id}:telemetry`) : undefined
  return (
    <div className="space-y-1.5 px-3 py-2.5 sm:px-4">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <div className="flex min-w-0 items-center gap-2 text-xs text-muted-foreground">
          <PackageIcon aria-hidden className="size-3.5 shrink-0" />
          <span>{t('Version')}</span>
          <span className="truncate font-mono text-foreground tabular-nums">
            <VisibleText text={versionLine(h)} />
          </span>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-3">
          {preset ? (
            <label className={cn(
              'inline-flex items-center gap-2 text-xs text-muted-foreground',
              work.busy !== null ? 'cursor-not-allowed opacity-64' : 'cursor-pointer',
            )}>
              <EyeOffIcon aria-hidden className="size-3.5 shrink-0" />
              <span>{t('Turn off telemetry')}</span>
              <Switch size="sm" aria-label={t('Turn off telemetry of {tool}', { tool: title })}
                checked={preset.on} disabled={work.busy !== null}
                onCheckedChange={on => work.preset(preset, Boolean(on))} />
            </label>
          ) : null}
          {preset && h.installed ? <span aria-hidden className="h-3.5 w-px bg-border" /> : null}
          {h.installed ? (
            <Button size="xs" variant="ghost-destructive" disabled={isRunningThis || isQueued}
              onClick={() => work.harness(h, 'remove')}>
              {work.busy === `${h.id}:remove` ? <Spinner /> : null}
              {isQueuedRemove ? t('Queued') : t('Remove')}
            </Button>
          ) : null}
        </div>
      </div>
      {h.installed ? <HarnessUpdateCheck h={h} work={work} profileId={profileId} /> : null}
      {versionFailure ? <div className="text-xs">{versionFailure}</div> : null}
      {telemetryFailure ? <div className="text-xs">{telemetryFailure}</div> : null}
    </div>
  )
}

/** What Claude Code uses: Anthropic, or one of the Anthropic-compatible endpoints. */
function ClaudeEndpoint({ view, work, profileId }: { view: HarnessesView; work: Work; profileId: string }) {
  const options = [
    { value: '', label: 'Anthropic' },
    ...view.endpoints.filter(e => e.kind === 'anthropic-compatible').map(e => ({ value: e.name, label: e.name })),
  ]
  if (options.length === 1) return null
  return (
    <SettingsRow title={t('Uses')} icon={<RouteIcon />} status={work.failed('claude-code:uses')}
      control={
        <OptionSelect value={view.claudeCode ?? ''} options={options} label={t('What Claude Code uses')}
          disabled={work.busy !== null}
          onChange={name => work.change('claude-code:uses', () => api.setClaudeCodeEndpoint(profileId, name || null))} />
      } />
  )
}

/** An install as it goes: a thin bar and what it does now. */
function InstallLine({ progress }: { progress: InstallProgress }) {
  const { value, text } = installLine(progress)
  return (
    <span className="flex flex-col gap-1">
      <Progress value={value} label={text} className="max-w-64" />
      <span>{text}</span>
    </span>
  )
}

/** The exit did not let it through to a host it needs (the Network view's «Agent access»). */
function ClosedLine({ host, onNetwork }: { host: string; onNetwork?: () => void }) {
  return (
    <span className="inline-flex flex-wrap items-center gap-x-2 text-warning-foreground">
      <span><VisibleText text={t('The exit does not let it reach {host}: the agent cannot work', { host })} /></span>
      {onNetwork ? (
        <InlineButton onClick={e => { e.stopPropagation(); onNetwork() }}>
          {t('Network')}
        </InlineButton>
      ) : null}
    </span>
  )
}
