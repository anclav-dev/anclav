/* Collapsible optional modules disclosure for «New profile»
   (`NewProfileDialog.tsx`): shows a crisp 1-line summary of active modules
   when collapsed and expands smoothly to all 4 module toggles (AI agents,
   Isolated Browser, Device Identity, Vault) plus browser OS and CPU overrides. */
import {
  BlocksIcon, BotIcon, ChevronDownIcon, ChevronRightIcon, CompassIcon, CpuIcon, KeyRoundIcon, RefreshCwIcon,
} from 'lucide-react'

import type { BrowserOs, CpuModelOption, DrawnDevice } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { Skeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import { modulesSummary } from './new-profile-model'
import type { NewProfileImageState } from './use-new-profile'

const OS_CHOICES: { value: BrowserOs; label: string }[] = [
  { value: 'linux', label: 'Linux' },
  { value: 'windows', label: 'Windows' },
  { value: 'macos', label: 'macOS' },
]

function isBrowserOs(v: unknown): v is BrowserOs {
  return v === 'linux' || v === 'windows' || v === 'macos'
}

function AgentsModuleRow({
  enabled,
  onEnabled,
}: {
  enabled: boolean
  onEnabled: (next: boolean) => void
}) {
  return (
    <div className="flex items-center justify-between gap-3 py-2.5">
      <div className="flex min-w-0 items-start gap-2">
        <BotIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('AI Agents')}</span>
          <span className="truncate text-xs text-muted-foreground">
            {t('AI Agents, API keys, agent managers, and request journal')}
          </span>
        </div>
      </div>
      <Switch
        aria-label={t('AI Agents')}
        checked={enabled}
        onCheckedChange={v => onEnabled(Boolean(v))}
      />
    </div>
  )
}

function browserUnavailableSubtitle(imageState: NewProfileImageState | null): string {
  if (imageState === 'missing') return t('Install a VM runtime first')
  if (imageState === 'outdated') return t('Update the VM runtime first')
  return t('The VM runtime has no Browser component')
}

function BrowserModuleRow({
  isDirectHost,
  agentsEnabled,
  imageState,
  checked,
  onChecked,
  os,
  onOs,
  matchDevice,
  onMatchDevice,
}: {
  isDirectHost: boolean
  agentsEnabled: boolean
  imageState: NewProfileImageState | null
  checked: boolean
  onChecked: (next: boolean) => void
  os: BrowserOs
  onOs: (next: BrowserOs) => void
  matchDevice: boolean
  onMatchDevice: (next: boolean) => void
}) {
  const unavailable = !isDirectHost && imageState !== null && imageState !== 'ready'
  const effectiveOs: BrowserOs = matchDevice ? 'linux' : os
  const subtitle = unavailable
    ? browserUnavailableSubtitle(imageState)
    : agentsEnabled
      ? t('For OAuth login and web in the same network')
      : t('Isolated Browser inside the VM network — isolated fingerprint, zero host leaks')
  return (
    <div className="flex flex-col">
      <div className="flex items-center justify-between gap-3 py-2.5">
        <div className="flex min-w-0 items-start gap-2">
          <CompassIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Isolated Browser')}</span>
            <span className="truncate text-xs text-muted-foreground">{subtitle}</span>
          </div>
        </div>
        <Switch
          aria-label={t('Isolated Browser')}
          checked={checked}
          disabled={!isDirectHost && imageState !== 'ready'}
          onCheckedChange={v => onChecked(Boolean(v))}
        />
      </div>

      {checked ? (
        <div className="flex flex-col gap-2.5 border-t border-border/60 ps-6 py-2.5">
          <div className="flex items-center justify-between gap-3">
            <span className="text-xs font-medium text-muted-foreground">{t('Browser OS')}</span>
            <ToggleGroup
              aria-label={t('Browser OS')}
              value={[effectiveOs]}
              onValueChange={next => {
                const chosen = next[0]
                if (!isBrowserOs(chosen)) return
                if (chosen !== 'linux' && matchDevice) onMatchDevice(false)
                onOs(chosen)
              }}
            >
              {OS_CHOICES.map(o => (
                <Toggle key={o.value} value={o.value} size="sm">{o.label}</Toggle>
              ))}
            </ToggleGroup>
          </div>
          <div className="flex items-center justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-0.5">
              <span className="text-xs font-medium text-foreground">{t('Match this VM')}</span>
              <span className="text-2xs text-muted-foreground">
                {t("Uses this VM's Linux OS and cores, with timezone and language from the exit")}
              </span>
            </div>
            <Switch
              aria-label={t('Match this VM')}
              checked={matchDevice}
              onCheckedChange={v => {
                const next = Boolean(v)
                onMatchDevice(next)
                if (next && os !== 'linux') onOs('linux')
              }}
            />
          </div>
        </div>
      ) : null}
    </div>
  )
}

function PersonaModuleRow({
  enabled,
  onEnabled,
  drawn,
  onDraw,
  cpuModels,
  cpuKey,
  onCpuKey,
}: {
  enabled: boolean
  onEnabled: (next: boolean) => void
  drawn: DrawnDevice | null
  onDraw: () => void
  cpuModels: readonly CpuModelOption[]
  cpuKey: string | null
  onCpuKey: (next: string) => void
}) {
  const effectiveCpu = cpuKey ?? drawn?.view.cpu ?? 'neoverse-n1'
  const cpuLabel = cpuModels.find(m => m.key === effectiveCpu)?.name ?? drawn?.hardware.cpu ?? effectiveCpu

  return (
    <div className="flex flex-col">
      <div className="flex items-center justify-between gap-3 py-2.5">
        <div className="flex min-w-0 items-start gap-2">
          <CpuIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Device Identity')}</span>
            <span className="truncate text-xs text-muted-foreground">
              {t('Unique per-VM hardware and OS identity instead of this computer')}
            </span>
          </div>
        </div>
        <Switch
          aria-label={t('Device Identity')}
          checked={enabled}
          onCheckedChange={v => onEnabled(Boolean(v))}
        />
      </div>

      {enabled ? (
        <div className="flex flex-col gap-2.5 border-t border-border/60 ps-6 py-2.5">
          <div className="flex items-center justify-between gap-2">
            {drawn ? (
              <div className="flex min-w-0 flex-col gap-0.5 tabular-nums">
                <span className="truncate text-xs text-foreground">
                  {drawn.view.user}@{drawn.view.hostname}
                </span>
                <span className="truncate text-2xs text-muted-foreground">
                  {cpuLabel} · {drawn.view.timezone}
                </span>
              </div>
            ) : (
              <div className="flex flex-col gap-1.5 py-0.5">
                <Skeleton className="h-3.5 w-36" />
                <Skeleton className="h-3 w-48" />
              </div>
            )}
            <IconButton label={t('Draw again')} disabled={!drawn} onClick={onDraw}>
              <RefreshCwIcon aria-hidden />
            </IconButton>
          </div>
          {cpuModels.length > 0 ? (
            <OptionSelect
              label={t('CPU model')}
              value={effectiveCpu}
              onChange={onCpuKey}
              options={cpuModels.map(m => ({ value: m.key, label: `${m.name} · ${m.seenIn}` }))}
            />
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

function VaultModuleRow({
  enabled,
  onEnabled,
}: {
  enabled: boolean
  onEnabled: (next: boolean) => void
}) {
  return (
    <div className="flex items-center justify-between gap-3 py-2.5">
      <div className="flex min-w-0 items-start gap-2">
        <KeyRoundIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Vault')}</span>
          <span className="truncate text-xs text-muted-foreground">
            {t('Encrypted passwords, 2FA codes, and notes for this profile')}
          </span>
        </div>
      </div>
      <Switch
        aria-label={t('Vault')}
        checked={enabled}
        onCheckedChange={v => onEnabled(Boolean(v))}
      />
    </div>
  )
}

export function ModulesSection({
  expanded,
  onToggle,
  isDirectHost = false,
  agentsEnabled,
  onAgentsEnabled,
  imageState,
  browserEnabled,
  onBrowserEnabled,
  browserOs,
  onBrowserOs,
  browserMatchDevice,
  onBrowserMatchDevice,
  personaEnabled,
  onPersonaEnabled,
  vaultEnabled,
  onVaultEnabled,
  drawn,
  onDraw,
  cpuModels,
  cpuKey,
  onCpuKey,
}: {
  expanded: boolean
  onToggle: () => void
  isDirectHost?: boolean
  agentsEnabled: boolean
  onAgentsEnabled: (next: boolean) => void
  imageState: NewProfileImageState | null
  browserEnabled: boolean
  onBrowserEnabled: (next: boolean) => void
  browserOs: BrowserOs
  onBrowserOs: (next: BrowserOs) => void
  browserMatchDevice: boolean
  onBrowserMatchDevice: (next: boolean) => void
  personaEnabled: boolean
  onPersonaEnabled: (next: boolean) => void
  vaultEnabled: boolean
  onVaultEnabled: (next: boolean) => void
  drawn: DrawnDevice | null
  onDraw: () => void
  cpuModels: readonly CpuModelOption[]
  cpuKey: string | null
  onCpuKey: (next: string) => void
}) {
  const browserActive = (isDirectHost || imageState === 'ready') && browserEnabled
  const summary = modulesSummary({
    agentsEnabled,
    browserEnabled: browserActive,
    personaEnabled: isDirectHost ? false : personaEnabled,
    vaultEnabled,
  })
  return (
    <div className="flex flex-col py-2.5">
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <BlocksIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          <div className="flex min-w-0 items-baseline gap-2">
            <span className="text-sm font-medium text-foreground">{t('Modules')}</span>
            <span className="truncate text-xs text-muted-foreground">{summary}</span>
          </div>
        </div>
        <Button
          size="xs"
          variant="ghost"
          aria-expanded={expanded}
          onClick={onToggle}
        >
          {t('Customize modules')}
          {expanded ? <ChevronDownIcon aria-hidden /> : <ChevronRightIcon aria-hidden />}
        </Button>
      </div>

      {expanded ? (
        <SettingsGroup variant="fold" className="mt-2.5">
          <AgentsModuleRow enabled={agentsEnabled} onEnabled={onAgentsEnabled} />
          <BrowserModuleRow
            isDirectHost={isDirectHost}
            agentsEnabled={agentsEnabled}
            imageState={imageState}
            checked={browserActive}
            onChecked={onBrowserEnabled}
            os={browserOs}
            onOs={onBrowserOs}
            matchDevice={browserMatchDevice}
            onMatchDevice={onBrowserMatchDevice}
          />
          {isDirectHost ? null : (
            <PersonaModuleRow
              enabled={personaEnabled}
              onEnabled={onPersonaEnabled}
              drawn={drawn}
              onDraw={onDraw}
              cpuModels={cpuModels}
              cpuKey={cpuKey}
              onCpuKey={onCpuKey}
            />
          )}
          <VaultModuleRow enabled={vaultEnabled} onEnabled={onVaultEnabled} />
        </SettingsGroup>
      ) : null}
    </div>
  )
}
