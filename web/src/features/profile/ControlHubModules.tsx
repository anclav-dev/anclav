/* Section 3 of the Control Hub: «Connected modules» — crisp 1-line hairline-divided
   rows strictly for active optional modules (AI Agents, Isolated Browser, Vault,
   Device Identity) plus «+ Manage modules». Ports live in the top VM status strip
   with zero duplication. */
import { useEffect, useState, type ReactNode } from 'react'
import {
  BotIcon, ChevronRightIcon, CompassIcon, CpuIcon, KeyRoundIcon, PlusIcon,
} from 'lucide-react'

import { api, errorMessage, type HarnessesView, type ProfileDetail, type ProfileSummary, type VaultEntrySummary } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { subscribeHarnesses, usePendingHarness } from '~/shared/machine-work'
import { profileModulesOf } from '~/shared/profile-modes'
import { useProfileSummary } from '~/shared/profiles-store'
import { STORAGE_KEYS } from '~/shared/storage'
import { Button, InlineButton } from '~/shared/ui/button'
import { ListRowButton } from '~/shared/ui/list-row'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { browserOf } from './browser-block'
import { ControlHubSection } from './ControlHubSection'
import type { ProfileView } from './profile-view'
import { subscribeVaultChanged } from './vault-events'
import { Hint, withHint } from '~/shared/ui/hint'

function ModuleRow({
  moduleKey,
  icon,
  label,
  summary,
  hint,
  onClick,
}: {
  moduleKey: string
  icon: ReactNode
  label: string
  summary: ReactNode
  /** What the module is for, or what its state means. */
  hint: string
  onClick: () => void
}) {
  return withHint(
    <ListRowButton
      flush
      size="picker"
      data-module-row={moduleKey}
      leading={icon}
      label={label}
      note={summary}
      trailing={(
        <ChevronRightIcon
          aria-hidden
          className="size-3.5 text-muted-foreground transition-transform duration-hover ease-out group-hover:translate-x-0.5 motion-reduce:transition-none motion-reduce:transform-none"
        />
      )}
      className="group px-4 first:rounded-t-2xl last:rounded-b-2xl transition-[background-color,scale,transform] duration-press ease-out active:scale-[0.99] motion-reduce:transition-none motion-reduce:transform-none motion-reduce:active:scale-100"
      onClick={onClick}
    />,
    hint,
  )
}

function AgentsModuleRow({ id, onOpen }: { id: string; onOpen: () => void }) {
  const harnesses = useLoad(() => api.harnesses(id), id)
  const [live, setLive] = useState<{ id: string; view: HarnessesView } | null>(null)
  useEffect(() => subscribeHarnesses(id, view => setLive({ id, view })), [id])
  const pendingHarness = usePendingHarness(id)
  const profileSummary = useProfileSummary(id)

  const view = live?.id === id ? live.view : harnesses.state.status === 'ready' ? harnesses.state.value : null
  const installed = view ? view.harnesses.filter(h => h.installed !== null) : null
  const activeInstallId = pendingHarness ?? profileSummary?.install?.package ?? null
  const activeTitle = activeInstallId
    ? (view?.harnesses.find(h => h.id === activeInstallId)?.title ?? activeInstallId)
    : null

  const summary = activeTitle ? (
    <span className="inline-flex items-center gap-1.5">
      <Spinner size="xs" />
      <span>{t('Installing {harnesses}…', { harnesses: activeTitle })}</span>
    </span>
  ) : installed === null ? null : installed.length === 0 ? (
    t('None installed')
  ) : (
    `${tn(installed.length, { one: 'Installed {n}', other: 'Installed {n}' })} · ${installed.slice(0, 3).map(h => h.title).join(', ')}`
  )

  return (
    <ModuleRow
      moduleKey="providers"
      icon={<BotIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
      label={t('AI Agents')}
      summary={summary}
      hint={t('Coding agents in this machine, their keys and sign-ins')}
      onClick={onOpen}
    />
  )
}

function browserSummary(profile: ProfileSummary, running: boolean): string {
  if (profile.browserCap === 'noLayer') return t('Needs Browser component')
  if (profile.browserCap === 'onServer') return t('Unavailable on server')
  if (profile.browserCap === 'notInstalled') return t('Not installed')
  if (profile.browserCap === 'needsRestart') return t('Restart to enable')
  if (running && profile.browserFailed) return t('Closed with an error', undefined, 'browser')
  if (running && profile.browserWaiting) return t('Page waiting')
  return running ? t('Ready') : t('Ready on start')
}

function browserHint(profile: ProfileSummary, running: boolean): string {
  if (profile.browserCap === 'noLayer') return t('The machine\'s system has no browser; get a newer one in Settings')
  if (profile.browserCap === 'onServer') return t('Only profiles on this computer have a browser')
  if (profile.browserCap === 'notInstalled') return t('The browser is not installed')
  if (profile.browserCap === 'needsRestart') return t('It is installed: restart the machine to use it')
  if (running && profile.browserFailed) return t('Closed with an error', undefined, 'browser')
  if (running && profile.browserWaiting) return t('A page waits to open in it')
  return t('A separate browser that goes out through this profile\'s exit')
}

function VaultModuleRow({ id, onOpen }: { id: string; onOpen: () => void }) {
  const [loaded, setLoaded] = useState<{ id: string; entries: VaultEntrySummary[] | null; error?: string } | null>(null)
  const [rev, setRev] = useState(0)
  useEffect(() => subscribeVaultChanged(id, () => setRev(r => r + 1)), [id])
  useEffect(() => {
    let live = true
    api.listVaultEntries(id).then(
      entries => { if (live) setLoaded({ id, entries }) },
      (e: unknown) => { if (live) setLoaded({ id, entries: null, error: errorMessage(e) }) },
    )
    return () => { live = false }
  }, [id, rev])

  const current = loaded?.id === id ? loaded : null
  const entries = current ? current.entries : null
  const totpCount = entries ? entries.filter(e => e.hasTotp).length : 0
  const summary = entries === null
    ? t('Enabled')
    : entries.length === 0
      ? t('No saved items')
      : totpCount > 0
        ? `${tn(entries.length, { one: '{n} item', other: '{n} items' })} · ${tn(totpCount, { one: '{n} 2FA', other: '{n} 2FA' })}`
        : tn(entries.length, { one: '{n} item', other: '{n} items' })

  return (
    <ModuleRow
      moduleKey="vault"
      hint={current?.error ?? t('Saved passwords and one-time codes; 2FA entries make the codes')}
      icon={<KeyRoundIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
      label={t('Vault')}
      summary={summary}
      onClick={onOpen}
    />
  )
}

export function ControlHubModules({
  profile,
  running,
  onOpen,
}: {
  profile: ProfileDetail
  running: boolean
  onOpen: (view: ProfileView) => void
}) {
  const row = useProfileSummary(profile.id)
  const live: ProfileSummary = row
    ? { ...profile, ...row, ...browserOf(row), components: row.components ?? profile.components }
    : profile
  const modules = profileModulesOf(live)
  const showBrowserRow = modules.browserEnabled || (live.browserCap === 'notInstalled' && profile.components.includes('browser'))
  const hasAnyOptionalModule = modules.agentsEnabled || showBrowserRow || Boolean(modules.vaultEnabled) || modules.personaEnabled
  const deviceSummary = [
    profile.device.hostname,
    profile.device.locale.replace(/\.UTF-8$/i, '').replace('_', '-'),
    profile.device.timezone,
  ].filter(Boolean).join(' · ')

  const activeModules = [
    modules.agentsEnabled ? t('AI Agents') : null,
    showBrowserRow ? t('Browser') : null,
    modules.vaultEnabled ? t('Vault') : null,
    modules.personaEnabled ? t('Device') : null,
  ].filter(Boolean)
  const collapsedSummary = activeModules.length > 0 ? activeModules.join(' · ') : t('None')

  return (
    <ControlHubSection
      data-control-hub-modules
      title={t('Connected modules')}
      storageKey={STORAGE_KEYS.profileModulesCollapsed}
      grouped
      summary={collapsedSummary}
      headerAction={(
        <Hint text={t('Turn optional parts on or off: agents, browser, vault, identity')}>
          <Button size="xs" variant="outline" onClick={() => onOpen('modules')}>
            <PlusIcon aria-hidden />
            <span>{t('Manage modules')}</span>
          </Button>
        </Hint>
      )}
    >
      {hasAnyOptionalModule ? (
        <>
          {modules.agentsEnabled ? (
            <AgentsModuleRow id={profile.id} onOpen={() => onOpen('providers')} />
          ) : null}
          {showBrowserRow ? (
            <ModuleRow
              moduleKey="browser"
              icon={<CompassIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
              label={t('Browser')}
              summary={browserSummary(live, running)}
              hint={browserHint(live, running)}
              onClick={() => onOpen('browser')}
            />
          ) : null}
          {modules.vaultEnabled ? (
            <VaultModuleRow id={profile.id} onOpen={() => onOpen('vault')} />
          ) : null}
          {modules.personaEnabled ? (
            <ModuleRow
              moduleKey="device"
              icon={<CpuIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
              label={t('Device')}
              summary={<VisibleText text={deviceSummary} />}
              hint={t('The hardware and system details programs in the machine see')}
              onClick={() => onOpen('device')}
            />
          ) : null}
        </>
      ) : (
        <p className="px-4 py-3 text-xs text-muted-foreground">
          {t('Optional modules like AI Agents, Browser, Vault, and Device Identity are off.')}{' '}
          <InlineButton tone="muted" onClick={() => onOpen('modules')}>
            {t('Manage modules')}
          </InlineButton>
        </p>
      )}
    </ControlHubSection>
  )
}
