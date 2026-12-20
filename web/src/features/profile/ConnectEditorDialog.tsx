/* Guided «Connect external app» dialog: pick a synced project folder (or
   attach one inline), pick any installed AI manager, AI IDE, or code editor
   to view step-by-step SSH instructions, then launch it on demand with SSH
   hosts auto-enabled. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CopyIcon, SquareTerminalIcon } from 'lucide-react'

import { api, type ExternalAppView, type ProfileDetail, type ProjectView } from '~/shared/api'
import { dualModeAgent, externalAppLaunchToast, rememberLastEditor } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { isAgentsEnabled } from '~/shared/profile-modes'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddProjectDialog } from './AddProjectDialog'
import { ConnectAppsList, FolderPickerBlock } from './ConnectAppsList'
import { ConnectHandoffBox } from './ConnectHandoffBox'
import { copySshCommand, openInTerminal } from './connect'
import { findAddedProject, guestHomePath, resolveDirectHostHome } from './connect-editor-model'
import { useHarnesses, useLaunchCli } from './useConnectCli'
import { useProjects } from './useProjects'

function copyValue(value: string, toast: string) {
  void clipboard.write(value).then(
    () => showToast(toast),
    (e: unknown) => showError(e),
  )
}

function useExternalApps(open: boolean): ExternalAppView[] | null {
  const [apps, setApps] = useState<ExternalAppView[] | null>(null)
  useEffect(() => {
    if (!open) return
    let live = true
    api.listExternalApps().then(
      list => { if (live) setApps(list) },
      (e: unknown) => {
        if (live) {
          setApps([])
          showError(e)
        }
      },
    )
    return () => { live = false }
  }, [open])
  return apps
}

type ConnectEditorDialogProps = {
  profile: ProfileDetail
  open: boolean
  initialGuestPath?: string
  initialAppId?: string
  onClose: () => void
  onProfileChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
}

export function ConnectEditorDialog(props: ConnectEditorDialogProps) {
  const [everOpened, setEverOpened] = useState(props.open)
  if (props.open && !everOpened) setEverOpened(true)
  if (!everOpened) return null
  return <ConnectEditorDialogInner {...props} />
}

function useConnectLaunch(
  profile: ProfileDetail,
  open: boolean,
  selectedPath: string,
  onProfileChange?: (p: ProfileDetail) => void,
) {
  const [connectingId, setConnectingId] = useState<string | null>(null)
  const [selectedApp, setSelectedApp] = useState<ExternalAppView | null>(null)
  const [resolvedAlias, setResolvedAlias] = useState<string | null>(null)
  const [enabledLocally, setEnabledLocally] = useState(false)
  const reqRef = useRef(0)
  const sshSyncRef = useRef(false)
  const activeProfileIdRef = useRef<string | null>(profile.id)

  useEffect(() => {
    activeProfileIdRef.current = profile.id
    return () => { activeProfileIdRef.current = null }
  }, [profile.id])

  useEffect(() => {
    reqRef.current += 1
  }, [open, profile.id])

  useEffect(() => () => { reqRef.current += 1 }, [])

  const reset = () => {
    setSelectedApp(null)
    setResolvedAlias(null)
    setConnectingId(null)
    setEnabledLocally(false)
  }

  const back = () => {
    reqRef.current += 1
    setConnectingId(null)
    setSelectedApp(null)
  }

  const launch = async (app: ExternalAppView) => {
    if (connectingId !== null) return
    const req = ++reqRef.current
    setConnectingId(app.id)
    try {
      const guestPath = selectedPath.startsWith('/') ? selectedPath : undefined
      const res = await api.connectExternalApp(profile.id, app.id, guestPath)
      if (req !== reqRef.current) return
      if (res.directRemote) rememberLastEditor(app.id)
      setResolvedAlias(res.sshAlias)
      if (!profile.sshConfigEnabled) {
        setEnabledLocally(true)
        onProfileChange?.({ ...profile, sshConfigEnabled: true })
      }
      showToast(externalAppLaunchToast(app, res.directRemote), 'success')
    } catch (e: unknown) {
      if (req !== reqRef.current) return
      showError(e)
    } finally {
      if (req === reqRef.current) setConnectingId(null)
    }
  }

  const markSshEnabled = useCallback(() => {
    if (!profile.sshConfigEnabled) {
      setEnabledLocally(true)
      onProfileChange?.({ ...profile, sshConfigEnabled: true })
    }
  }, [profile, onProfileChange])

  const ensureSshConfig = useCallback(() => {
    if (profile.sshConfigEnabled || enabledLocally || sshSyncRef.current) return
    const targetId = profile.id
    sshSyncRef.current = true
    void api.setSshConfig(true).then(
      () => {
        sshSyncRef.current = false
        if (activeProfileIdRef.current === targetId) markSshEnabled()
      },
      (e: unknown) => {
        sshSyncRef.current = false
        if (activeProfileIdRef.current === targetId) showError(e)
      },
    )
  }, [profile.id, profile.sshConfigEnabled, enabledLocally, markSshEnabled])

  return {
    connectingId,
    selectedApp,
    setSelectedApp,
    resolvedAlias,
    enabledLocally,
    markSshEnabled,
    ensureSshConfig,
    reset,
    back,
    launch,
  }
}

function useHomePath(profile: ProfileDetail, open: boolean): string {
  const { id, name, state, serverName, runtimeMode } = profile
  const isDirect = runtimeMode === 'direct_host'
  const [resolved, setResolved] = useState<{ key: string; path: string } | null>(null)
  const key = `${id}:${state}:${serverName ?? ''}`
  useEffect(() => {
    if (!open || !isDirect) return
    let live = true
    void resolveDirectHostHome({ id, name, state, serverName }).then(path => {
      if (live && path) setResolved({ key, path })
    })
    return () => { live = false }
  }, [open, isDirect, key, id, name, state, serverName])
  if (!isDirect) return guestHomePath(profile.device.user)
  return resolved?.key === key ? resolved.path : '~'
}

function ConnectDialogFooter({
  showQuickCopy, sshEnabled, isLocal, onCopyHost, onCopySshCommand,
}: {
  showQuickCopy: boolean
  sshEnabled: boolean
  isLocal: boolean
  onCopyHost: () => void
  onCopySshCommand: () => void
}) {
  const notes = (!sshEnabled || isLocal) ? (
    <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs text-muted-foreground">
      {!sshEnabled ? <span>{t('SSH hosts will be enabled automatically when you connect.')}</span> : null}
      {isLocal ? <span>{t('If the machine is stopped, connecting over SSH starts it automatically.')}</span> : null}
    </div>
  ) : null

  if (showQuickCopy) {
    return (
      <DialogFooter className="flex-col gap-2 sm:flex-col sm:items-stretch">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <Button size="xs" variant="outline" onClick={onCopyHost}>
              <CopyIcon aria-hidden />
              {t('Copy host')}
            </Button>
            <Button size="xs" variant="outline" onClick={onCopySshCommand}>
              <SquareTerminalIcon aria-hidden />
              {t('Copy SSH command')}
            </Button>
          </div>
          <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
        </div>
        {notes}
      </DialogFooter>
    )
  }

  return (
    <DialogFooter className="sm:items-center">
      {notes ?? <div className="flex-1" />}
      <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
    </DialogFooter>
  )
}

const HOME_CHOICE = '__anclav_home__'

function copyProfileSshCommand(profileId: string, alias: string, sshEnabled: boolean) {
  if (sshEnabled) {
    const command = `ssh ${alias}`
    copyValue(command, t('Copied {command}', { command }))
    return
  }
  void copySshCommand(profileId)
}

function ConnectEditorDialogInner({
  profile, open, initialGuestPath, initialAppId, onClose, onProfileChange, onOpenProviders,
}: ConnectEditorDialogProps) {
  const agentsEnabled = isAgentsEnabled(profile)
  const { projects, replace } = useProjects(profile.id)
  const apps = useExternalApps(open)
  const { harnesses, harnessesError, replaceHarnesses, retryHarnesses } = useHarnesses(profile.id, open && agentsEnabled)
  const [manualPath, setManualPath] = useState<string | null>(initialGuestPath ?? null)
  const [addOpen, setAddOpen] = useState(false)
  const [dismissedInitial, setDismissedInitial] = useState(false)
  const [tracked, setTracked] = useState({ open, id: profile.id, initial: initialGuestPath, appId: initialAppId })

  const homePath = useHomePath(profile, open)
  const selectedPath = manualPath === HOME_CHOICE ? homePath : (manualPath ?? projects?.[0]?.guestPath ?? homePath)
  const flow = useConnectLaunch(profile, open, selectedPath, onProfileChange)
  const cli = useLaunchCli(profile, open, initialAppId, selectedPath, replaceHarnesses, onClose)

  if (tracked.open !== open || tracked.id !== profile.id || tracked.initial !== initialGuestPath || tracked.appId !== initialAppId) {
    const switchedProfile = tracked.id !== profile.id
    setTracked({ open, id: profile.id, initial: initialGuestPath, appId: initialAppId })
    if (!open || switchedProfile) setAddOpen(false)
    if (open) {
      setManualPath(initialGuestPath ?? null)
      setDismissedInitial(false)
      flow.reset()
      cli.resetCli()
    }
  }

  const autoSelected = !dismissedInitial && initialAppId && apps ? (apps.find(a => a.id === initialAppId) ?? null) : null
  const activeApp = flow.selectedApp ?? autoSelected
  const activeAgent = activeApp ? dualModeAgent(activeApp.id) : null
  const installedHarnessIds = harnesses === null
    ? null
    : new Set(harnesses.filter(h => h.installed !== null).map(h => h.id))
  const cliInstalled = !agentsEnabled || !activeAgent || installedHarnessIds === null
    ? null
    : installedHarnessIds.has(activeAgent.harnessId)
  const alias = flow.resolvedAlias ?? (profile.sshAlias || `anclav-${profile.id}`)
  const sshEnabled = profile.sshConfigEnabled || flow.enabledLocally
  const handleBack = () => { setDismissedInitial(true); flow.back(); cli.cancelCli() }
  const handleCopyHandoff = (value: string, toast: string) => {
    if (value === alias || value.startsWith('ssh ') || value === `cmux ssh ${alias}` || value === `hc machine add ${alias}`) {
      flow.ensureSshConfig()
    }
    copyValue(value, toast)
  }
  const providersAction = agentsEnabled && onOpenProviders ? () => { onClose(); onOpenProviders() } : undefined
  const handleAdded = (next: ProjectView[]) => {
    const added = findAddedProject(projects ?? [], next)
    replace(next)
    refreshProfiles()
    if (added) setManualPath(added.guestPath)
  }

  return (
    <>
      <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
        <DialogPopup className="max-w-dialog-md">
          <DialogHeader>
            <DialogTitle>{t('Connect external app')}</DialogTitle>
            <DialogDescription className="flex flex-wrap items-center gap-1.5">
              <VisibleText text={profile.name} />
              <span aria-hidden>·</span>
              <span className="font-mono text-foreground/80 select-text"><VisibleText text={alias} /></span>
            </DialogDescription>
          </DialogHeader>
          <DialogPanel>
            <FolderPickerBlock
              projects={projects ?? []} homePath={homePath} selectedPath={selectedPath}
              onSelect={p => setManualPath(p === homePath ? HOME_CHOICE : p)}
              onAddFolder={() => setAddOpen(true)} onCopy={copyValue}
            />
            {activeApp ? (
              <ConnectHandoffBox
                app={activeApp} sshAlias={alias} guestPath={selectedPath}
                directHost={profile.runtimeMode === 'direct_host'}
                agentsEnabled={agentsEnabled}
                launching={flow.connectingId === activeApp.id}
                launchingCli={cli.launchingCli}
                installingCli={cli.installingCli}
                cliInstalled={cliInstalled}
                harnessesError={harnessesError}
                onBack={handleBack}
                onLaunch={app => void flow.launch(app)}
                onLaunchCli={agent => void cli.launchCli(agent)}
                onInstallAndLaunchCli={agent => void cli.installAndLaunchCli(agent)}
                onRetryHarnesses={retryHarnesses}
                onCopy={handleCopyHandoff}
                onEnsureSshConfig={flow.ensureSshConfig}
                onOpenProviders={providersAction}
              />
            ) : (
              <ConnectAppsList
                apps={apps} alias={alias} connectingId={flow.connectingId}
                installedHarnessIds={installedHarnessIds}
                agentsEnabled={agentsEnabled}
                onSelect={flow.setSelectedApp} onLaunch={app => void flow.launch(app)}
                onTerminal={() => { openInTerminal(profile.id); onClose() }}
                onOpenProviders={providersAction}
              />
            )}
          </DialogPanel>
          <ConnectDialogFooter
            showQuickCopy={!activeApp && apps !== null} sshEnabled={sshEnabled} isLocal={profile.location === 'local'}
            onCopyHost={() => { flow.ensureSshConfig(); copyValue(alias, t('Copied {host}', { host: alias })) }}
            onCopySshCommand={() => copyProfileSshCommand(profile.id, alias, sshEnabled)}
          />
        </DialogPopup>
      </Dialog>
      <AddProjectDialog profileId={profile.id} open={addOpen} onClose={() => setAddOpen(false)} onAdded={handleAdded} />
    </>
  )
}
