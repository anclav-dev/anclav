/* Settings → Servers (ADR 0019): one compact card of collapsible `FoldRow`
   rows matching `ProxyLibrarySection` (docs/DESIGN.md §13). Clicking a server
   folds open its health check, root onboarding, problems, hosted profiles,
   keys, connection route, reboot auto-start, and remove action. */
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  EllipsisIcon, FingerprintIcon, KeyRoundIcon, LayersIcon, PencilIcon, PlugIcon, PowerIcon, RefreshCwIcon, RouteIcon, ServerIcon,
  Trash2Icon, TriangleAlertIcon, UserPlusIcon,
} from 'lucide-react'

import { api, type DiscoveredSshHostView, type ServerView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { ServerRestartBanner } from '~/shared/server-restart-banner'
import { useServerRestartForServer } from '~/shared/server-restarts-store'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddServerDialog } from './AddServerDialog'
import { DiscoveredServersSection } from './DiscoveredServersSection'
import { EditServerDialog } from './EditServerDialog'
import { HealthLine } from './HealthLine'
import { RouteRows } from './RouteRows'
import { ServerPartRow } from './ServerPartRow'
import { serverProblemInfo } from './server-problems'

function serverTone(server: ServerView, hasRestart: boolean): DotTone {
  const h = server.health
  if (h.state === 'unreachable') return 'broken'
  if (h.state === 'checked') {
    if (!server.usable || hasRestart || h.facts?.swap) return 'attention'
    return 'ok'
  }
  return 'off'
}

function serverSummary(server: ServerView): string {
  const h = server.health
  const state = h.state === 'unreachable'
    ? t('Unreachable')
    : h.state === 'checked'
      ? (server.usable ? t('Ready') : t('Machines cannot run here'))
      : t('Not checked yet')
  const modeTag = server.supportsMicroVm
    ? t('KVM · MicroVMs')
    : server.supportsDirectHost
      ? t('Direct VPS · 1 profile')
      : null
  const parts: string[] = [state, ...(modeTag ? [modeTag] : []), `${server.user}@${server.host}:${server.port}`]
  if (server.profiles.length > 0) {
    parts.push(tn(server.profiles.length, { one: '{n} profile', other: '{n} profiles' }))
  }
  return parts.join(' · ')
}

export function ServerSettings({ layoutReady = true }: { layoutReady?: boolean } = {}) {
  const { state, reload } = useLoad(() => api.listServers(), 'servers')
  const [changed, setChanged] = useState<ServerView[] | null>(null)
  const [discovered, setDiscovered] = useState<DiscoveredSshHostView[]>([])
  const [refreshingDiscovered, setRefreshingDiscovered] = useState(false)
  const [openId, setOpenId] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [prefill, setPrefill] = useState<DiscoveredSshHostView | null>(null)
  const discoverSeqRef = useRef(0)

  const refreshDiscovered = useCallback((reportError = false) => {
    const seq = ++discoverSeqRef.current
    setRefreshingDiscovered(true)
    api.discoverSshServers().then(
      hosts => { if (discoverSeqRef.current === seq) setDiscovered(hosts) },
      (e: unknown) => { if (discoverSeqRef.current === seq && reportError) showError(e) },
    ).finally(() => {
      if (discoverSeqRef.current === seq) setRefreshingDiscovered(false)
    })
  }, [])

  useEffect(() => {
    const seq = ++discoverSeqRef.current
    api.discoverSshServers().then(
      hosts => { if (discoverSeqRef.current === seq) setDiscovered(hosts) },
      () => {},
    )
    return () => { discoverSeqRef.current += 1 }
  }, [])

  const list = changed ?? (state.status === 'ready' ? state.value : null)
  const put = (s: ServerView) => setChanged((list ?? []).some(x => x.id === s.id)
    ? (list ?? []).map(x => (x.id === s.id ? s : x))
    : [...(list ?? []), s])
  const onAdded = (s: ServerView) => {
    put(s)
    setOpenId(s.id)
    refreshDiscovered(false)
  }
  const openAdd = (host: DiscoveredSshHostView | null) => {
    setPrefill(host)
    setAdding(true)
  }

  if (!list) {
    return state.status === 'error' ? (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the servers")}</span>
        <span className="text-xs text-muted-foreground"><VisibleText text={state.message} /></span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    ) : (
      <div className="flex flex-col gap-2.5" aria-busy="true" aria-label={t('Loading the servers')}>
        <Skeleton shape="card" className="h-40 w-full" />
      </div>
    )
  }
  return (
    <>
      <Spotlight target="settings:servers" ready={layoutReady}>
        <SettingsSection
          title={t('Servers')}
          icon={<ServerIcon aria-hidden />}
          headerAction={<Button size="xs" variant="outline" onClick={() => openAdd(null)}>{t('Add server')}</Button>}
        >
          <SettingsNote>
            <p className="text-xs text-muted-foreground">
              {t('Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).')}
            </p>
          </SettingsNote>
          {list.length === 0 ? (
            <SettingsNote>
              {t('No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).')}
            </SettingsNote>
          ) : (
            list.map(s => (
              <ServerFoldRow
                key={s.id}
                server={s}
                open={openId === s.id}
                onOpenChange={open => setOpenId(open ? s.id : null)}
                onChange={put}
                onEdited={updated => {
                  put(updated)
                  refreshDiscovered(false)
                }}
                onRemoved={() => {
                  setChanged(list.filter(x => x.id !== s.id))
                  if (openId === s.id) setOpenId(null)
                  refreshDiscovered(false)
                }}
              />
            ))
          )}
        </SettingsSection>
      </Spotlight>
      <DiscoveredServersSection
        hosts={discovered}
        refreshing={refreshingDiscovered}
        onRefresh={() => refreshDiscovered(true)}
        onAdd={host => openAdd(host)}
      />
      <AddServerDialog
        open={adding}
        initial={prefill}
        onOpenChange={open => { setAdding(open); if (!open) setPrefill(null) }}
        onAdded={onAdded}
      />
    </>
  )
}

function RootUserRow({ server, hasProfiles, onChange }: { server: ServerView; hasProfiles: boolean; onChange: (s: ServerView) => void }) {
  const [busy, setBusy] = useState(false)
  const setup = () => {
    setBusy(true)
    api.setupServerUser(server.id).then(onChange, showError).finally(() => setBusy(false))
  }
  return (
    <SettingsRow title={t('Connected as root')} icon={<UserPlusIcon />}
      description={t('Machines can run as root, or you can create a dedicated non-root anclav user without sudo.')}
      status={hasProfiles ? <span>{t('Delete the profiles on this server before changing its address or login.')}</span> : undefined}
      control={
        <Button size="xs" variant="outline" disabled={busy || hasProfiles} onClick={setup}>
          {busy ? <Spinner /> : <UserPlusIcon />}
          {t('Create anclav user')}
        </Button>
      } />
  )
}

function ServerProblemsRows({ server }: { server: ServerView }) {
  const isDirectOnly = !server.supportsMicroVm && server.supportsDirectHost
  const visible = isDirectOnly
    ? (server.directProblems ?? server.health.problems.filter(p => p !== 'noKvm' && p !== 'kvmDenied'))
    : server.health.problems
  return (
    <>
      {isDirectOnly ? (
        <SettingsRow
          title={t('Direct VPS mode (no /dev/kvm)')}
          icon={<ServerIcon />}
          description={t('1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.')}
        />
      ) : null}
      {visible.map(p => {
        const info = serverProblemInfo(p, server.user)
        return (
          <SettingsRow key={p} title={info.title} icon={<TriangleAlertIcon className="text-warning" />}
            description={info.fix}>
            {info.command ? <CommandBlock command={info.command} /> : null}
          </SettingsRow>
        )
      })}
    </>
  )
}

function ServerTitle({ server }: { server: ServerView }) {
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      <VisibleText text={server.name} />
      {server.health.state === 'checked' && server.supportsMicroVm ? (
        <Badge size="sm" variant="quiet">{t('KVM · MicroVMs')}</Badge>
      ) : server.health.state === 'checked' && server.supportsDirectHost ? (
        <Badge size="sm" variant="secondary">{t('Direct VPS · 1 profile')}</Badge>
      ) : null}
    </span>
  )
}

function ServerFoldBody({ server, restart, hasProfiles, onChange, onEdit, onRemove }: {
  server: ServerView
  restart: ReturnType<typeof useServerRestartForServer>
  hasProfiles: boolean
  onChange: (s: ServerView) => void
  onEdit: () => void
  onRemove: () => void
}) {
  const autoStart = (on: boolean) => {
    onChange({ ...server, autoStart: on })
    api.setServerAutoStart(server.id, on).then(onChange, (e: unknown) => { onChange(server); showError(e) })
  }
  return (
    <SettingsGroup variant="fold">
      {restart ? (
        <SettingsNote>
          <ServerRestartBanner notice={restart} />
        </SettingsNote>
      ) : null}
      <SettingsRow title={t('State')} icon={<PlugIcon />} description={<HealthLine server={server} />} />
      {server.isRoot ? <RootUserRow server={server} hasProfiles={hasProfiles} onChange={onChange} /> : null}
      <ServerProblemsRows server={server} />
      {server.health.facts?.swap ? (
        <SettingsRow title={t('Swap is on')} icon={<TriangleAlertIcon className="text-warning" />}
          description={t('The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.')} />
      ) : null}
      {server.health.state === 'checked' ? <ServerPartRow server={server} onChange={onChange} /> : null}
      {hasProfiles ? (
        <SettingsRow title={t('Hosted profiles')} icon={<LayersIcon />}>
          <div className="flex flex-wrap gap-1.5">
            {server.profiles.map(name => (
              <Badge key={name} variant="quiet"><VisibleText text={name} /></Badge>
            ))}
          </div>
        </SettingsRow>
      ) : null}
      <SettingsRow title={t('Login')} icon={<KeyRoundIcon />}
        description={server.ownKey ? <VisibleText text={t('Key «{name}» from ~/.ssh', { name: server.ownKey })} /> : t('A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:')}
        control={<span className="font-mono text-xs text-muted-foreground"><VisibleText text={`${server.user}@${server.host}:${server.port}`} /></span>}>
        {server.publicKey ? <CommandBlock command={server.publicKey} /> : null}
      </SettingsRow>
      {server.hostKey ? (
        <SettingsRow title={t('Server’s key')} icon={<FingerprintIcon />}
          description={t('Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.')}>
          <CommandBlock command={server.hostKey} />
        </SettingsRow>
      ) : null}
      <RouteRows server={server} onChange={onChange} icon={<RouteIcon />} />
      <SettingsRow title={t('Start machines again after a reboot')} icon={<PowerIcon />}
        description={t('When the app reaches the server after it restarted, the machines that ran start again.')}
        control={<Switch aria-label={t('Start machines again after a reboot')} checked={server.autoStart}
          onCheckedChange={v => autoStart(Boolean(v))} />} />
      <SettingsFooter>
        {hasProfiles ? (
          <span className="text-xs text-muted-foreground">
            {t('Delete the profiles on this server before removing it.')}
          </span>
        ) : null}
        <div className="ms-auto flex items-center gap-2">
          <Button size="xs" variant="outline" onClick={onEdit}>
            <PencilIcon aria-hidden />
            {t('Edit server')}
          </Button>
          <Button size="xs" variant="destructive-outline" disabled={hasProfiles} onClick={onRemove}>
            <Trash2Icon />
            {t('Remove server')}
          </Button>
        </div>
      </SettingsFooter>
    </SettingsGroup>
  )
}

function ServerFoldRow({ server, open, onOpenChange, onChange, onEdited, onRemoved }: {
  server: ServerView
  open: boolean
  onOpenChange: (open: boolean) => void
  onChange: (s: ServerView) => void
  onEdited: (s: ServerView) => void
  onRemoved: () => void
}) {
  const [checking, setChecking] = useState(false)
  const [editing, setEditing] = useState(false)
  const [removing, setRemoving] = useState(false)
  const restart = useServerRestartForServer(server.id)
  const hasProfiles = server.profiles.length > 0
  const check = () => {
    setChecking(true)
    api.checkServer(server.id).then(onChange, showError).finally(() => setChecking(false))
  }
  const remove = () => {
    setRemoving(false)
    api.removeServer(server.id).then(onRemoved, showError)
  }

  return (
    <>
      <FoldRow
        icon={<ServerIcon />}
        tone={serverTone(server, Boolean(restart))}
        title={<ServerTitle server={server} />}
        label={server.name}
        summary={<VisibleText text={serverSummary(server)} />}
        open={open}
        onOpenChange={onOpenChange}
        actions={(
          <div className="flex items-center gap-1">
            <Button size="xs" variant="outline" disabled={checking} onClick={check}>
              {checking ? <Spinner /> : <RefreshCwIcon />}
              {t('Check')}
            </Button>
            <Menu>
              <MenuTrigger
                render={<IconButton label={t('More actions')} />}
              >
                <EllipsisIcon aria-hidden />
              </MenuTrigger>
              <MenuPopup align="end">
                <MenuItem onClick={() => setEditing(true)}>
                  <PencilIcon aria-hidden />
                  {t('Edit server')}
                </MenuItem>
                <MenuItem variant="destructive" disabled={hasProfiles} onClick={() => setRemoving(true)}>
                  <Trash2Icon aria-hidden />
                  {t('Remove server')}
                </MenuItem>
              </MenuPopup>
            </Menu>
          </div>
        )}
      >
        <ServerFoldBody
          server={server}
          restart={restart}
          hasProfiles={hasProfiles}
          onChange={onChange}
          onEdit={() => setEditing(true)}
          onRemove={() => setRemoving(true)}
        />
      </FoldRow>
      <EditServerDialog server={server} open={editing} onOpenChange={setEditing} onSaved={onEdited} />
      <ConfirmDialog open={removing} title={<VisibleText text={t('Remove server «{name}»?', { name: server.name })} />}
        action={t('Remove server')} destructive onClose={() => setRemoving(false)} onConfirm={remove}>
        {t('The app forgets the server and its key. Nothing on the server is changed.')}
      </ConfirmDialog>
    </>
  )
}
