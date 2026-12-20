/* The profile «Modules» section's cards (`ModuleCardsGrid` / `ModuleCard`):
   icon, title, switch, description, status badge and «Configure», which opens
   the module's own settings section. */
import type { ReactNode } from 'react'
import { BlocksIcon, BotIcon, ChevronRightIcon, CompassIcon, KeyRoundIcon, MonitorIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Panel } from '~/shared/ui/panel'
import { Switch } from '~/shared/ui/switch'
import { Hint } from '~/shared/ui/hint'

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

      <div className="flex flex-wrap items-center justify-between gap-2 stage-panel-border-t pt-2.5">
        <div className="flex min-w-0 max-w-full items-center gap-2">
          <Badge variant={statusVariant} size="sm" className="min-w-0 max-w-full" title={statusLabel}>
            <span className="truncate">{statusLabel}</span>
          </Badge>
          {hint ? <span className="truncate text-2xs text-muted-foreground">{hint}</span> : null}
        </div>
        <Hint wrap text={configureDisabled ? t('Turn it on first') : ''}>
          <Button size="xs" variant="outline" className="shrink-0" disabled={configureDisabled} onClick={onConfigure}>
            {t('Configure')}
            <ChevronRightIcon aria-hidden />
          </Button>
        </Hint>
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
          hint={!agentsEnabled ? t('Enable to configure') : undefined}
          checked={agentsEnabled}
          switchDisabled={agentsBusy}
          onCheckedChange={onToggleAgents}
          configureDisabled={!agentsEnabled}
          onConfigure={() => onSelect('agents')}
        />
        <ModuleCard
          icon={<CompassIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('Browser')}
          description={t('Browser in the machine’s network, with its own fingerprint: nothing leaks from this computer')}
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
          icon={<MonitorIcon aria-hidden className="size-5 shrink-0 text-muted-foreground" />}
          title={t('Device')}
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
