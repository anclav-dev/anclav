/* Guided «Connect external app» dialog: pick a synced project folder (or
   attach one inline), pick any installed AI manager, AI IDE, or code editor
   to view step-by-step SSH instructions, then launch it on demand with SSH
   hosts auto-enabled. */
import { useEffect, useRef, useState } from 'react'
import {
  ChevronRightIcon, CopyIcon, ExternalLinkIcon, FolderIcon, HelpCircleIcon, HomeIcon, PlusIcon, SquareTerminalIcon,
} from 'lucide-react'

import { api, type ExternalAppView, type ProfileDetail, type ProjectView } from '~/shared/api'
import { rememberLastEditor } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button, IconButton } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddProjectDialog } from './AddProjectDialog'
import { AppIcon, ConnectHandoffBox } from './ConnectHandoffBox'
import { copySshCommand, openInTerminal } from './connect'
import {
  appRoleDescription, findAddedProject, guestHomePath, resolveDirectHostHome, splitExternalApps,
} from './connect-editor-model'
import { useProjects } from './useProjects'

const APPS_SKELETON_ROWS = 3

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

export function ConnectEditorDialog(props: {
  profile: ProfileDetail
  open: boolean
  initialGuestPath?: string
  onClose: () => void
  onProfileChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
}) {
  if (!props.open) return null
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
      showToast(
        res.directRemote ? t('Opened in {app}', { app: app.title }) : t('Opened {app}', { app: app.title }),
        'success',
      )
    } catch (e: unknown) {
      if (req !== reqRef.current) return
      showError(e)
    } finally {
      if (req === reqRef.current) setConnectingId(null)
    }
  }

  return {
    connectingId,
    selectedApp,
    setSelectedApp,
    resolvedAlias,
    enabledLocally,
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

const HOME_CHOICE = '__anclav_home__'

function ConnectEditorDialogInner({ profile, open, initialGuestPath, onClose, onProfileChange, onOpenProviders }: {
  profile: ProfileDetail
  open: boolean
  initialGuestPath?: string
  onClose: () => void
  onProfileChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
}) {
  const { projects, replace } = useProjects(profile.id)
  const apps = useExternalApps(open)
  const [manualPath, setManualPath] = useState<string | null>(initialGuestPath ?? null)
  const [addOpen, setAddOpen] = useState(false)
  const [tracked, setTracked] = useState({ open, id: profile.id, initial: initialGuestPath })

  const homePath = useHomePath(profile, open)
  const selectedPath = manualPath === HOME_CHOICE
    ? homePath
    : (manualPath ?? projects?.[0]?.guestPath ?? homePath)
  const flow = useConnectLaunch(profile, open, selectedPath, onProfileChange)

  if (tracked.open !== open || tracked.id !== profile.id || tracked.initial !== initialGuestPath) {
    const switchedProfile = tracked.id !== profile.id
    setTracked({ open, id: profile.id, initial: initialGuestPath })
    if (!open || switchedProfile) setAddOpen(false)
    if (open) {
      setManualPath(initialGuestPath ?? null)
      flow.reset()
    }
  }

  const alias = flow.resolvedAlias ?? (profile.sshAlias || `anclav-${profile.id}`)
  const sshEnabled = profile.sshConfigEnabled || flow.enabledLocally

  const handleCopyHost = () => {
    copyValue(alias, t('Copied {host}', { host: alias }))
  }

  const handleCopySshCommand = () => {
    if (sshEnabled) {
      const command = `ssh ${alias}`
      copyValue(command, t('Copied {command}', { command }))
      return
    }
    void copySshCommand(profile.id)
  }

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
              <span className="font-mono text-foreground/80 select-text">{alias}</span>
            </DialogDescription>
          </DialogHeader>
          <DialogPanel>
            <FolderPickerBlock projects={projects ?? []} homePath={homePath} selectedPath={selectedPath}
              onSelect={p => setManualPath(p === homePath ? HOME_CHOICE : p)} onAddFolder={() => setAddOpen(true)} />
            {flow.selectedApp ? (
              <ConnectHandoffBox
                app={flow.selectedApp}
                sshAlias={alias}
                guestPath={selectedPath}
                launching={flow.connectingId === flow.selectedApp.id}
                onBack={flow.back}
                onLaunch={app => void flow.launch(app)}
                onCopy={copyValue}
                onOpenProviders={onOpenProviders ? () => { onClose(); onOpenProviders() } : undefined}
              />
            ) : (
              <AppsListBlock
                apps={apps}
                alias={alias}
                connectingId={flow.connectingId}
                onSelect={flow.setSelectedApp}
                onLaunch={app => void flow.launch(app)}
                onTerminal={() => { openInTerminal(profile.id); onClose() }}
                onCopyHost={handleCopyHost}
                onCopySshCommand={handleCopySshCommand}
              />
            )}
          </DialogPanel>
          <DialogFooter className="sm:items-center">
            <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs text-muted-foreground">
              {!sshEnabled ? <span>{t('SSH hosts will be enabled automatically when you connect.')}</span> : null}
              {profile.location === 'local' ? (
                <span>{t('If the machine is stopped, connecting over SSH starts it automatically.')}</span>
              ) : null}
            </div>
            <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
          </DialogFooter>
        </DialogPopup>
      </Dialog>
      <AddProjectDialog profileId={profile.id} open={addOpen} onClose={() => setAddOpen(false)} onAdded={handleAdded} />
    </>
  )
}

function FolderPickerBlock({ projects, homePath, selectedPath, onSelect, onAddFolder }: {
  projects: readonly ProjectView[]
  homePath: string
  selectedPath: string
  onSelect: (path: string) => void
  onAddFolder: () => void
}) {
  const options: SelectOption<string>[] = [
    ...projects.map(p => ({ value: p.guestPath, label: p.name, icon: <FolderIcon aria-hidden /> })),
    { value: homePath, label: t('Machine home (~)'), icon: <HomeIcon aria-hidden /> },
  ]
  if (!options.some(o => o.value === selectedPath)) {
    options.unshift({ value: selectedPath, label: selectedPath, icon: <FolderIcon aria-hidden /> })
  }
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-foreground">{t('Project folder')}</span>
        <Button size="xs" variant="outline" onClick={onAddFolder}>
          <PlusIcon aria-hidden />
          {t('Add folder…')}
        </Button>
      </div>
      <OptionSelect
        value={selectedPath}
        options={options}
        onChange={onSelect}
        label={t('Choose a folder in the machine')}
      />
      <div className="flex items-center justify-between gap-2 rounded-md border border-border/60 bg-muted/40 px-2.5 py-1.5">
        <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground/80 select-text">
          <VisibleText text={selectedPath} />
        </span>
        <IconButton
          label={t('Copy path {path}', { path: selectedPath })}
          onClick={() => copyValue(selectedPath, t('Copied {path}', { path: selectedPath }))}
        >
          <CopyIcon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}

function AppsListBlock({ apps, alias, connectingId, onSelect, onLaunch, onTerminal, onCopyHost, onCopySshCommand }: {
  apps: ExternalAppView[] | null
  alias: string
  connectingId: string | null
  onSelect: (app: ExternalAppView) => void
  onLaunch: (app: ExternalAppView) => void
  onTerminal: () => void
  onCopyHost: () => void
  onCopySshCommand: () => void
}) {
  if (apps === null) {
    return (
      <div className="py-1">
        <RowsSkeleton rows={APPS_SKELETON_ROWS} label={t('Loading apps')} />
      </div>
    )
  }
  const { installed, notInstalled } = splitExternalApps(apps)
  return (
    <div className="flex flex-col gap-2">
      <span className="text-xs font-medium text-foreground">{t('Apps on this computer')}</span>
      <div className="divide-y divide-border/60 overflow-hidden rounded-md border border-border/60">
        {installed.map(app => (app.directRemote ? (
          <div key={app.id} className="flex items-center">
            <ListRowButton
              flush
              className="min-w-0 flex-1"
              leading={<AppIcon app={app} />}
              label={app.title}
              description={appRoleDescription(app)}
              trailing={connectingId === app.id
                ? <Spinner size="xs" />
                : <ExternalLinkIcon aria-hidden className="size-3.5 text-muted-foreground" />}
              disabled={connectingId !== null}
              onClick={() => onLaunch(app)}
            />
            <div className="shrink-0 pe-1.5">
              <IconButton
                label={t('How to use {app}', { app: app.title })}
                disabled={connectingId !== null}
                onClick={() => onSelect(app)}
              >
                <HelpCircleIcon aria-hidden />
              </IconButton>
            </div>
          </div>
        ) : (
          <ListRowButton
            key={app.id}
            flush
            leading={<AppIcon app={app} />}
            label={app.title}
            description={appRoleDescription(app)}
            trailing={<ChevronRightIcon aria-hidden className="size-3.5 text-muted-foreground" />}
            disabled={connectingId !== null}
            onClick={() => onSelect(app)}
          />
        )))}
        <ListRowButton
          flush
          leading={<SquareTerminalIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={t('Terminal')}
          note={<span className="font-mono">{`ssh ${alias}`}</span>}
          description={t('Run claude, opencode, or codex in the machine')}
          trailing={<ExternalLinkIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          onClick={onTerminal}
        />
      </div>
      <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
        <Button size="xs" variant="outline" onClick={onCopyHost}>
          <CopyIcon aria-hidden />
          {t('Copy host')}
        </Button>
        <Button size="xs" variant="outline" onClick={onCopySshCommand}>
          <SquareTerminalIcon aria-hidden />
          {t('Copy SSH command')}
        </Button>
      </div>
      {notInstalled.length > 0 ? (
        <span className="text-xs text-muted-foreground">
          {t('Not installed: {apps}', { apps: notInstalled.map(a => a.title).join(', ') })}
        </span>
      ) : null}
    </div>
  )
}
