/* Profile «Modules» section: the optional modules as a card grid (AI agents,
   Browser, Device, and Vault), each with its switch; a card's «Configure» goes
   straight to that module's own settings section (`providers`, `browser`,
   `device`, `vault`), with no page in between. The same component shows the
   browser's, device's and vault's sections, so the restart and remove dialogs
   stay mounted at its root and toggling never unmounts an open confirmation. */
import { useEffect, useState } from 'react'

import { runInTerminal } from '~/features/terminal'
import { api, errorMessage, type ProfileDetail } from '~/shared/api'
import { queueDirectBrowserAutoInstall, startDirectBrowserInstall } from '~/shared/direct-browser-setup'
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
import { ModuleCardsGrid, type ModuleId } from './ModuleCards'
import type { ProfileView } from './profile-view'
import { moduleSection } from './sections'
import { VaultSection } from './VaultSection'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'

export type { ModuleId } from './ModuleCards'

/** The modules with a settings section of their own here (AI agents' is «AI Agents»). */
export type ShownModule = Exclude<ModuleId, 'agents'>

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
      if (updated.runtimeMode === 'direct_host') {
        if (updated.state === 'running' && updated.browserCap === 'noLayer') {
          startDirectBrowserInstall(updated.id, runInTerminal, id => {
            api.getProfile(id).then(onChange, () => {})
          })
          return
        }
        if (updated.state !== 'running') {
          queueDirectBrowserAutoInstall(updated.id)
          return
        }
      }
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

type ModuleSettingsProps = {
  module: ShownModule
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onResources: () => void
  browserInstalled: boolean
  onBrowserInstalledRunning: () => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}

/** A module's own settings, the section the person opened: no page in
 *  between, the switch stays on its card in «Modules». */
function ModuleSettings({
  module, profile, onChange, onResources, browserInstalled, onBrowserInstalledRunning, onOpenTransfer,
  onOpenExtensionSettings, onOpenSecretsSettings,
}: ModuleSettingsProps) {
  if (module === 'vault') return <VaultSection profile={profile} onOpenSecretsSettings={onOpenSecretsSettings} hideTitle />
  if (module === 'device') return <DeviceSection profile={profile} onChange={onChange} onResources={onResources} hideTitle />
  return browserInstalled ? (
    <BrowserSection
      profile={profile}
      onChange={onChange}
      hideRemoveMenu
      onOpenTransfer={onOpenTransfer}
      onOpenExtensionSettings={onOpenExtensionSettings}
    />
  ) : (
    <BrowserNotInstalled profile={profile} onChange={onChange} onInstalledRunning={onBrowserInstalledRunning} />
  )
}

export function ModulesSection({
  profile,
  onChange,
  onResources,
  module,
  onOpen,
  onOpenTransfer,
  onOpenExtensionSettings,
  onOpenSecretsSettings,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onResources: () => void
  /** The module whose settings are open; none shows the cards. */
  module?: ShownModule
  /** Opens a section of the settings: a card's «Configure» goes straight to its module's. */
  onOpen?: (view: ProfileView) => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}) {
  const machine = useMachine(profile.id, profile.state)
  const guard = useEndingGuard(profile.id, machine.act, machine.restart)
  const actions = useModuleActions(profile, onChange)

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
      {!module ? (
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
          onSelect={id => onOpen?.(moduleSection(id))}
        />
      ) : (
        <ModuleSettings
          module={module}
          profile={profile}
          onChange={onChange}
          onResources={onResources}
          browserInstalled={browserInstalled}
          onBrowserInstalledRunning={() => actions.promptRestart('browser')}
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
