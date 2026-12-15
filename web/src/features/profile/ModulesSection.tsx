/* Profile «Modules» section: shows available optional modules as a clean card
   grid (AI agents, Isolated Browser, Device Identity, and Vault) and drills into a single
   module's dedicated configuration view on «Configure» (or via deep-links
   `#profile/<id>/agents`, `#profile/<id>/browser`, and `#profile/<id>/device`).
   Dialogs stay mounted at the section root so toggling a module never unmounts
   an open confirmation. */
import { useEffect, useState } from 'react'
import { BotIcon, CompassIcon, CpuIcon, KeyRoundIcon } from 'lucide-react'

import { api, errorMessage, type ProfileDetail } from '~/shared/api'
import { showFailure } from '~/shared/failure-toast'
import { t } from '~/shared/i18n'
import { isAgentsEnabled, isPersonaEnabled, isVaultEnabled } from '~/shared/profile-modes'
import { refreshProfiles } from '~/shared/profiles-store'
import {
  AlertDialog, AlertDialogClose, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogPopup,
  AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'

import { BrowserNotInstalled } from './BrowserInstall'
import { BrowserSection } from './BrowserSection'
import { DeviceSection } from './DeviceSection'
import {
  AgentsDetailCard, ModuleCardsGrid, ModuleDetailHeader, PersonaDisabledCard, VaultDisabledCard, type ModuleId,
} from './ModuleCards'
import { VaultSection } from './VaultSection'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'

export type { ModuleId } from './ModuleCards'

function RemoveBrowserDialog({
  open,
  onClose,
  onRemove,
}: {
  open: boolean
  onClose: () => void
  onRemove: (forgetData: boolean) => void
}) {
  return (
    <AlertDialog open={open} onOpenChange={v => { if (!v) onClose() }}>
      <AlertDialogPopup>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('Remove the browser?')}</AlertDialogTitle>
          <AlertDialogDescription>
            {t('The machine is without it from its next start. Its data in the machine (sign-ins, cookies, history) can stay, for when it is installed again.')}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose render={<Button variant="outline" />}>{t('Cancel')}</AlertDialogClose>
          <Button variant="outline" onClick={() => onRemove(false)}>{t('Keep its data')}</Button>
          <Button variant="destructive" onClick={() => onRemove(true)}>{t('Delete its data')}</Button>
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}

function useDiskBrowserLayer(shouldCheck: boolean): boolean {
  const [available, setAvailable] = useState(false)
  useEffect(() => {
    if (!shouldCheck) return
    let active = true
    api.appSettings().then(
      s => { if (active) setAvailable(Boolean(s.image && !s.image.outdated && s.image.hasBrowser)) },
      () => { if (active) setAvailable(false) },
    )
    return () => { active = false }
  }, [shouldCheck])
  return shouldCheck && available
}

function useModuleActions(profile: ProfileDetail, onChange: (p: ProfileDetail) => void) {
  const [agentsBusy, setAgentsBusy] = useState(false)
  const [browserBusy, setBrowserBusy] = useState(false)
  const [personaBusy, setPersonaBusy] = useState(false)
  const [vaultBusy, setVaultBusy] = useState(false)
  const [askRemove, setAskRemove] = useState(false)
  const [askRestart, setAskRestart] = useState(false)
  const [restartReason, setRestartReason] = useState<'browser' | 'device'>('browser')

  const promptRestart = (reason: 'browser' | 'device') => {
    setRestartReason(reason)
    setAskRestart(true)
  }

  const toggleAgents = (next: boolean) => {
    setAgentsBusy(true)
    api.setAgentsEnabled(profile.id, next).then(updated => {
      onChange(updated)
      refreshProfiles()
    }, (e: unknown) => showError(e)).finally(() => setAgentsBusy(false))
  }

  const toggleBrowser = (next: boolean) => {
    if (!next) {
      setAskRemove(true)
      return
    }
    setBrowserBusy(true)
    api.setBrowserInstalled(profile.id, true, false).then(updated => {
      setBrowserBusy(false)
      onChange(updated)
      refreshProfiles()
      if (updated.state === 'running' && updated.browserCap === 'needsRestart') promptRestart('browser')
    }, (e: unknown) => {
      setBrowserBusy(false)
      showFailure(errorMessage(e), e)
    })
  }

  const removeBrowser = (forgetData: boolean) => {
    setAskRemove(false)
    setBrowserBusy(true)
    api.setBrowserInstalled(profile.id, false, forgetData).then(updated => {
      setBrowserBusy(false)
      onChange(updated)
      refreshProfiles()
    }, (e: unknown) => {
      setBrowserBusy(false)
      showError(e)
    })
  }

  const togglePersona = (next: boolean) => {
    setPersonaBusy(true)
    api.setPersonaEnabled(profile.id, next).then(updated => {
      onChange(updated)
      refreshProfiles()
      if (updated.state === 'running') promptRestart('device')
    }, (e: unknown) => showError(e)).finally(() => setPersonaBusy(false))
  }

  const toggleVault = (next: boolean) => {
    setVaultBusy(true)
    api.setVaultEnabled(profile.id, next).then(updated => {
      onChange(updated)
      refreshProfiles()
    }, (e: unknown) => showError(e)).finally(() => setVaultBusy(false))
  }

  return {
    agentsBusy,
    browserBusy,
    personaBusy,
    vaultBusy,
    askRemove,
    setAskRemove,
    askRestart,
    setAskRestart,
    restartReason,
    promptRestart,
    toggleAgents,
    toggleBrowser,
    removeBrowser,
    togglePersona,
    toggleVault,
  }
}

type ModuleDetailProps = {
  activeModule: ModuleId
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onResources: () => void
  onProviders?: () => void
  agentsEnabled: boolean
  browserInstalled: boolean
  browserBlocked: boolean
  personaEnabled: boolean
  vaultEnabled: boolean
  actions: ReturnType<typeof useModuleActions>
  onBack: () => void
  hideDetailHeader?: boolean
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}

function ModuleDetailView({
  activeModule, profile, onChange, onResources, onProviders, agentsEnabled, browserInstalled,
  browserBlocked, personaEnabled, vaultEnabled, actions, onBack, hideDetailHeader = false, onOpenTransfer,
  onOpenExtensionSettings, onOpenSecretsSettings,
}: ModuleDetailProps) {
  const headerConfig = activeModule === 'agents'
    ? {
        icon: <BotIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />,
        title: t('AI Agents'),
        checked: agentsEnabled,
        disabled: actions.agentsBusy,
        onToggle: actions.toggleAgents,
      }
    : activeModule === 'browser'
      ? {
          icon: <CompassIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />,
          title: t('Isolated Browser'),
          checked: browserInstalled,
          disabled: actions.browserBusy || browserBlocked,
          onToggle: actions.toggleBrowser,
        }
      : activeModule === 'vault'
        ? {
            icon: <KeyRoundIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />,
            title: t('Vault'),
            checked: vaultEnabled,
            disabled: actions.vaultBusy,
            onToggle: actions.toggleVault,
          }
        : {
            icon: <CpuIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />,
            title: t('Device Identity'),
            checked: personaEnabled,
            disabled: actions.personaBusy,
            onToggle: actions.togglePersona,
          }

  return (
    <>
      {!hideDetailHeader ? (
        <ModuleDetailHeader
          icon={headerConfig.icon}
          title={headerConfig.title}
          checked={headerConfig.checked}
          switchDisabled={headerConfig.disabled}
          onCheckedChange={headerConfig.onToggle}
          onBack={onBack}
        />
      ) : null}
      {activeModule === 'agents' ? (
        <AgentsDetailCard
          enabled={agentsEnabled}
          busy={actions.agentsBusy}
          onEnable={() => actions.toggleAgents(true)}
          onOpenProviders={onProviders}
        />
      ) : activeModule === 'browser' ? (
        <div className="flex flex-col gap-6">
          {browserInstalled ? (
            <BrowserSection
              profile={profile}
              onChange={onChange}
              hideRemoveMenu
              onOpenTransfer={onOpenTransfer}
              onOpenExtensionSettings={onOpenExtensionSettings}
            />
          ) : (
            <BrowserNotInstalled
              profile={profile}
              onChange={onChange}
              onInstalledRunning={() => actions.promptRestart('browser')}
            />
          )}
        </div>
      ) : activeModule === 'vault' ? (
        vaultEnabled ? (
          <VaultSection profile={profile} onOpenSecretsSettings={onOpenSecretsSettings} hideTitle />
        ) : (
          <VaultDisabledCard busy={actions.vaultBusy} onEnable={() => actions.toggleVault(true)} />
        )
      ) : personaEnabled ? (
        <DeviceSection profile={profile} onChange={onChange} onResources={onResources} hideTitle />
      ) : (
        <PersonaDisabledCard busy={actions.personaBusy} onEnable={() => actions.togglePersona(true)} />
      )}
    </>
  )
}

export function ModulesSection({
  profile,
  onChange,
  onResources,
  onProviders,
  initialFocus,
  onFocusChange,
  hideDetailHeader = false,
  onOpenTransfer,
  onOpenExtensionSettings,
  onOpenSecretsSettings,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onResources: () => void
  onProviders?: () => void
  initialFocus?: ModuleId
  onFocusChange?: (module: ModuleId | null) => void
  /** Hide the redundant ModuleDetailHeader back bar when hosted in `ProfileSettingsView`. */
  hideDetailHeader?: boolean
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}) {
  const machine = useMachine(profile.id, profile.state)
  const guard = useEndingGuard(profile.id, machine.act, machine.restart)
  const actions = useModuleActions(profile, onChange)

  const [activeModule, setActiveModule] = useState<ModuleId | null>(() => initialFocus ?? null)
  const [prevInitialFocus, setPrevInitialFocus] = useState(initialFocus)
  if (initialFocus !== prevInitialFocus) {
    setPrevInitialFocus(initialFocus)
    setActiveModule(initialFocus ?? null)
  }

  const selectModule = (next: ModuleId | null) => {
    setActiveModule(next)
    onFocusChange?.(next)
  }

  const isDirectHost = profile.runtimeMode === 'direct_host'
  const agentsEnabled = isAgentsEnabled(profile)
  const browserInstalled = profile.components.includes('browser')
  const diskHasBrowserLayer = useDiskBrowserLayer(!isDirectHost && !browserInstalled && profile.browserCap === 'noLayer')
  const browserOnServer = !isDirectHost && !browserInstalled && profile.browserCap === 'onServer'
  const browserNeedsImage = !isDirectHost && !browserInstalled && profile.browserCap === 'noLayer' && !diskHasBrowserLayer
  const browserBlocked = browserOnServer || browserNeedsImage
  const personaEnabled = !isDirectHost && isPersonaEnabled(profile)
  const vaultEnabled = isVaultEnabled(profile)

  return (
    <section className="flex flex-col gap-6">
      {activeModule === null ? (
        <ModuleCardsGrid
          isDirectHost={isDirectHost}
          agentsEnabled={agentsEnabled}
          agentsBusy={actions.agentsBusy}
          browserInstalled={browserInstalled}
          browserOnServer={browserOnServer}
          browserNeedsImage={browserNeedsImage}
          browserBlocked={browserBlocked}
          browserBusy={actions.browserBusy}
          personaEnabled={personaEnabled}
          personaBusy={actions.personaBusy}
          vaultEnabled={vaultEnabled}
          vaultBusy={actions.vaultBusy}
          onToggleAgents={actions.toggleAgents}
          onToggleBrowser={actions.toggleBrowser}
          onTogglePersona={actions.togglePersona}
          onToggleVault={actions.toggleVault}
          onSelect={selectModule}
        />
      ) : (
        <ModuleDetailView
          activeModule={activeModule}
          profile={profile}
          onChange={onChange}
          onResources={onResources}
          onProviders={onProviders}
          agentsEnabled={agentsEnabled}
          browserInstalled={browserInstalled}
          browserBlocked={browserBlocked}
          personaEnabled={personaEnabled}
          vaultEnabled={vaultEnabled}
          actions={actions}
          onBack={() => selectModule(null)}
          hideDetailHeader={hideDetailHeader}
          onOpenTransfer={onOpenTransfer}
          onOpenExtensionSettings={onOpenExtensionSettings}
          onOpenSecretsSettings={onOpenSecretsSettings}
        />
      )}

      <ConfirmDialog
        open={actions.askRestart}
        title={t('Restart the machine now?')}
        action={t('Restart now')}
        cancel={t('Later')}
        onClose={() => actions.setAskRestart(false)}
        onConfirm={guard.restart}
      >
        {actions.restartReason === 'browser'
          ? t('The machine gets the browser when it starts again.')
          : t('The machine applies the device change when it starts again.')}
      </ConfirmDialog>

      <RemoveBrowserDialog
        open={actions.askRemove}
        onClose={() => actions.setAskRemove(false)}
        onRemove={actions.removeBrowser}
      />

      {guard.dialog}
    </section>
  )
}
