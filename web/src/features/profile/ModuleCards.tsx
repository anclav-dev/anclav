/* Presentational building blocks for the profile «Modules» section:
   - `ModuleCardsGrid` / `ModuleCard`: the default overview grid of module cards
     (icon, title, switch, description, status badge, Configure button);
   - `ModuleDetailHeader`: the top bar inside a single module's settings view
     («← Modules» back button, module title, and its direct toggle switch);
   - `AgentsDetailCard`: detail view for AI agents (what surfaces it reveals,
     quick jump to Providers when enabled, 1-click enable when off);
   - `PersonaDisabledCard`: empty state with a 1-click enable action when the
     user lands on the Device Identity detail view while it is off. */
import type { ReactNode } from 'react'
import { ArrowLeftIcon, BlocksIcon, BotIcon, ChevronRightIcon, CompassIcon, CpuIcon, KeyRoundIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '~/shared/ui/empty'
import { Panel } from '~/shared/ui/panel'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'

export type ModuleId = 'agents' | 'browser' | 'device' | 'vault'

function ModuleCard({
  icon,
  title,
  description,
  statusLabel,
  statusVariant,
  hint,
  checked,
  switchDisabled,
  onCheckedChange,
  configureDisabled,
  onConfigure,
}: {
  icon: ReactNode
  title: string
  description: string
  statusLabel: string
  statusVariant: 'success' | 'secondary' | 'warning'
  hint?: string
  checked: boolean
  switchDisabled: boolean
  onCheckedChange: (next: boolean) => void
  configureDisabled: boolean
  onConfigure: () => void
}) {
  return (
    <Panel role="article" aria-label={title} className="flex flex-col justify-between gap-3 rounded-xl p-3.5 sm:p-3.5">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-2.5">
          {icon}
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{title}</span>
            <p className="text-xs text-muted-foreground">{description}</p>
          </div>
        </div>
        <Switch
          aria-label={title}
          checked={checked}
          disabled={switchDisabled}
          onCheckedChange={v => onCheckedChange(Boolean(v))}
        />
      </div>

      <div className="flex items-center justify-between gap-2 stage-panel-border-t pt-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <Badge variant={statusVariant} size="sm">{statusLabel}</Badge>
          {hint ? <span className="truncate text-2xs text-muted-foreground">{hint}</span> : null}
        </div>
        <Button size="xs" variant="outline" disabled={configureDisabled} onClick={onConfigure}>
          {t('Configure')}
          <ChevronRightIcon aria-hidden />
        </Button>
      </div>
    </Panel>
  )
}

export function ModuleCardsGrid({
  isDirectHost = false,
  agentsEnabled,
  agentsBusy,
  browserInstalled,
  browserOnServer,
  browserNeedsImage,
  browserBlocked,
  browserBusy,
  personaEnabled,
  personaBusy,
  vaultEnabled,
  vaultBusy,
  onToggleAgents,
  onToggleBrowser,
  onTogglePersona,
  onToggleVault,
  onSelect,
}: {
  isDirectHost?: boolean
  agentsEnabled: boolean
  agentsBusy: boolean
  browserInstalled: boolean
  browserOnServer: boolean
  browserNeedsImage: boolean
  browserBlocked: boolean
  browserBusy: boolean
  personaEnabled: boolean
  personaBusy: boolean
  vaultEnabled: boolean
  vaultBusy: boolean
  onToggleAgents: (next: boolean) => void
  onToggleBrowser: (next: boolean) => void
  onTogglePersona: (next: boolean) => void
  onToggleVault: (next: boolean) => void
  onSelect: (id: ModuleId) => void
}) {
  const browserStatus = browserInstalled
    ? { label: t('Enabled'), variant: 'success' as const }
    : browserOnServer
      ? { label: t('Unavailable'), variant: 'secondary' as const }
      : browserNeedsImage
        ? { label: t('Needs Browser component'), variant: 'warning' as const }
        : { label: t('Off'), variant: 'secondary' as const }

  const browserHint = browserOnServer
    ? t('Browser is not available on a server')
    : !browserInstalled && !browserNeedsImage
      ? t('Enable to configure')
      : undefined

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center gap-2">
        <BlocksIcon aria-hidden className="size-4 text-muted-foreground" />
        <h2 className="text-sm font-medium text-foreground">{t('Modules')}</h2>
      </div>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <ModuleCard
          icon={<BotIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('AI Agents')}
          description={t('AI Agents, API keys, agent managers, and request journal')}
          statusLabel={agentsEnabled ? t('Enabled') : t('Off')}
          statusVariant={agentsEnabled ? 'success' : 'secondary'}
          checked={agentsEnabled}
          switchDisabled={agentsBusy}
          onCheckedChange={onToggleAgents}
          configureDisabled={false}
          onConfigure={() => onSelect('agents')}
        />
        <ModuleCard
          icon={<CompassIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('Isolated Browser')}
          description={t('Isolated Browser inside the VM network — isolated fingerprint, zero host leaks')}
          statusLabel={browserStatus.label}
          statusVariant={browserStatus.variant}
          hint={browserHint}
          checked={browserInstalled}
          switchDisabled={browserBusy || browserBlocked}
          onCheckedChange={onToggleBrowser}
          configureDisabled={!browserInstalled && !browserNeedsImage}
          onConfigure={() => onSelect('browser')}
        />
        <ModuleCard
          icon={<CpuIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('Device Identity')}
          description={t('Unique per-VM hardware and OS identity instead of this computer')}
          statusLabel={isDirectHost ? t('Unavailable') : personaEnabled ? t('Enabled') : t('Off')}
          statusVariant={!isDirectHost && personaEnabled ? 'success' : 'secondary'}
          hint={isDirectHost ? t('Requires microVM (KVM)') : !personaEnabled ? t('Enable to configure') : undefined}
          checked={!isDirectHost && personaEnabled}
          switchDisabled={isDirectHost || personaBusy}
          onCheckedChange={onTogglePersona}
          configureDisabled={isDirectHost || !personaEnabled}
          onConfigure={() => onSelect('device')}
        />
        <ModuleCard
          icon={<KeyRoundIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('Vault')}
          description={t('Encrypted passwords, 2FA codes, and notes for this profile')}
          statusLabel={vaultEnabled ? t('Enabled') : t('Off')}
          statusVariant={vaultEnabled ? 'success' : 'secondary'}
          hint={!vaultEnabled ? t('Enable to configure') : undefined}
          checked={vaultEnabled}
          switchDisabled={vaultBusy}
          onCheckedChange={onToggleVault}
          configureDisabled={!vaultEnabled}
          onConfigure={() => onSelect('vault')}
        />
      </div>
    </div>
  )
}

export function ModuleDetailHeader({
  icon,
  title,
  checked,
  switchDisabled,
  onCheckedChange,
  onBack,
}: {
  icon: ReactNode
  title: string
  checked: boolean
  switchDisabled: boolean
  onCheckedChange: (next: boolean) => void
  onBack: () => void
}) {
  return (
    <div className="flex items-center justify-between gap-3 border-b border-border/60 pb-3">
      <div className="flex min-w-0 items-center gap-2">
        <Button size="xs" variant="ghost" onClick={onBack}>
          <ArrowLeftIcon aria-hidden />
          {t('Modules')}
        </Button>
        <span aria-hidden className="text-muted-foreground">/</span>
        {icon}
        <h2 className="truncate text-sm font-medium text-foreground">{title}</h2>
      </div>
      <Switch
        aria-label={title}
        checked={checked}
        disabled={switchDisabled}
        onCheckedChange={v => onCheckedChange(Boolean(v))}
      />
    </div>
  )
}

export function AgentsDetailCard({
  enabled,
  busy,
  onEnable,
  onOpenProviders,
}: {
  enabled: boolean
  busy: boolean
  onEnable: () => void
  onOpenProviders?: () => void
}) {
  if (!enabled) {
    return (
      <Panel flush>
        <Empty size="compact">
          <EmptyHeader>
            <EmptyMedia variant="icon"><BotIcon /></EmptyMedia>
            <EmptyTitle>{t('AI Agents are off')}</EmptyTitle>
            <EmptyDescription>
              {t('Enable to show AI Agents, Request journal, SSH Connect, and Host Bridge. Saved keys and installed tools are kept when off.')}
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button disabled={busy} onClick={onEnable}>
              {busy ? <Spinner /> : null}
              {t('Enable AI Agents')}
            </Button>
          </EmptyContent>
        </Empty>
      </Panel>
    )
  }
  return (
    <Panel className="flex flex-col gap-4">
      <div className="flex items-start gap-3">
        <BotIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 flex-col gap-1">
          <span className="text-sm font-medium text-foreground">{t('AI Agents are enabled')}</span>
          <p className="text-xs text-muted-foreground">
            {t('Shows AI Agents, Request journal, SSH Connect, and Host Bridge. Turning this off hides them without deleting saved keys or installed tools.')}
          </p>
        </div>
      </div>
      {onOpenProviders ? (
        <div className="flex items-center justify-end border-t border-border/60 pt-3">
          <Button size="xs" variant="outline" onClick={onOpenProviders}>
            {t('Open AI Agents')}
            <ChevronRightIcon aria-hidden />
          </Button>
        </div>
      ) : null}
    </Panel>
  )
}

export function PersonaDisabledCard({
  busy,
  onEnable,
}: {
  busy: boolean
  onEnable: () => void
}) {
  return (
    <Panel flush>
      <Empty size="compact">
        <EmptyHeader>
          <EmptyMedia variant="icon"><CpuIcon /></EmptyMedia>
          <EmptyTitle>{t('Device Identity is off')}</EmptyTitle>
          <EmptyDescription>
            {t('Unique per-VM hardware and OS identity instead of this computer')}
          </EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button disabled={busy} onClick={onEnable}>
            {busy ? <Spinner /> : null}
            {t('Enable Device Identity')}
          </Button>
        </EmptyContent>
      </Empty>
    </Panel>
  )
}

export function VaultDisabledCard({
  busy,
  onEnable,
}: {
  busy: boolean
  onEnable: () => void
}) {
  return (
    <Panel flush>
      <Empty size="compact">
        <EmptyHeader>
          <EmptyMedia variant="icon"><KeyRoundIcon /></EmptyMedia>
          <EmptyTitle>{t('Vault is off')}</EmptyTitle>
          <EmptyDescription>
            {t('Enable to store encrypted passwords, 2FA codes, and notes strictly for this profile. Saved entries are kept when off.')}
          </EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button disabled={busy} onClick={onEnable}>
            {busy ? <Spinner /> : null}
            {t('Enable Vault')}
          </Button>
        </EmptyContent>
      </Empty>
    </Panel>
  )
}
