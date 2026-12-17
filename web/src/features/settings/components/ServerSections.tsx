/* Settings → Servers (ADR 0019): one compact card of collapsible `FoldRow`
   rows matching `ProxyLibrarySection` (docs/DESIGN.md §13). A server's fold
   starts with its state in one plain line and at most one action (add the
   key, install), then its hosted profiles, route and reboot auto-start; the
   technical rest (system facts, fixes, the app's part, root onboarding, keys
   and the server's identity) is under a quiet «More». */
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  EllipsisIcon, LayersIcon, PencilIcon, PowerIcon, RefreshCwIcon, RouteIcon, ServerIcon, Trash2Icon,
} from 'lucide-react'

import { api, type DiscoveredSshHostView, type ServerView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { ServerRestartBanner } from '~/shared/server-restart-banner'
import { useServerRestartForServer } from '~/shared/server-restarts-store'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { Hint } from '~/shared/ui/hint'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddServerDialog } from './AddServerDialog'
import { DiscoveredServersSection } from './DiscoveredServersSection'
import { EditServerDialog } from './EditServerDialog'
import { RouteRows } from './RouteRows'
import { ServerMore } from './ServerMore'
import { useAutoPartCheck } from './use-part-update'
import { useServerInstall } from './use-server-install'
import { ServerStatusRow } from './ServerStatusRow'
import { ServerSwapRow } from './ServerSwapRow'
import { asksForKey } from './server-key'
import { ServerKeyDialog } from './ServerKeyDialog'
import { serverStateWord, serverStatus, serverToneHint } from './server-status'

function serverTone(server: ServerView, hasRestart: boolean): DotTone {
  const tone = serverStatus(server).tone
  return tone === 'ok' && hasRestart ? 'attention' : tone
}

function serverSummary(server: ServerView): string {
  const parts: string[] = [serverStateWord(server), `${server.user}@${server.host}:${server.port}`]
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
      <SettingsGroupSkeleton rows={3} title headerAction description control="actions" label={t('Loading the servers')} />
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
              {t('On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).')}
            </p>
          </SettingsNote>
          {list.length === 0 ? (
            <SettingsNote>
              {t('No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.')}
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

function ServerTitle({ server }: { server: ServerView }) {
  const mode = serverStatus(server).mode
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      <VisibleText text={server.name} />
      {mode === 'direct' ? <Badge size="sm" variant="secondary">{t('Direct VPS')}</Badge> : null}
    </span>
  )
}

function ServerFoldBody({ server, restart, hasProfiles, onChange, onAddKey, onEdit, onRemove }: {
  server: ServerView
  restart: ReturnType<typeof useServerRestartForServer>
  hasProfiles: boolean
  onChange: (s: ServerView) => void
  onAddKey: () => void
  onEdit: () => void
  onRemove: () => void
}) {
  const install = useServerInstall(server, onChange)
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
      <ServerStatusRow server={server} install={install} onAddKey={onAddKey} />
      {server.health.facts?.swap || server.health.facts?.swapWipe ? <ServerSwapRow server={server} onChange={onChange} /> : null}
      {hasProfiles ? (
        <SettingsRow title={t('Hosted profiles')} icon={<LayersIcon />}>
          <div className="flex flex-wrap gap-1.5">
            {server.profiles.map(name => (
              <Badge key={name} variant="quiet"><VisibleText text={name} /></Badge>
            ))}
          </div>
        </SettingsRow>
      ) : null}
      <RouteRows server={server} onChange={onChange} icon={<RouteIcon />} />
      <SettingsRow title={t('Start machines again after a reboot')} icon={<PowerIcon />}
        description={t('When the app reaches the server after it restarted, the machines that ran start again.')}
        control={<Switch aria-label={t('Start machines again after a reboot')} checked={server.autoStart}
          onCheckedChange={v => autoStart(Boolean(v))} />} />
      <ServerMore server={server} hasProfiles={hasProfiles} install={install} onChange={onChange} />
      <SettingsFooter>
        {hasProfiles ? (
          <span className="text-xs text-muted-foreground">
            {t('Delete the profiles on this server before removing it.')}
          </span>
        ) : null}
        <div className="ms-auto flex items-center gap-2">
          <Hint text={t('Change its name, address, login or key')}>
            <Button size="xs" variant="outline" onClick={onEdit}>
              <PencilIcon aria-hidden />
              {t('Edit server')}
            </Button>
          </Hint>
          <Hint wrap text={hasProfiles ? '' : t('The app forgets it; nothing on the server changes')}>
            <Button size="xs" variant="destructive-outline" disabled={hasProfiles} onClick={onRemove}>
              <Trash2Icon />
              {t('Remove server')}
            </Button>
          </Hint>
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
  const [asking, setAsking] = useState(false)
  const restart = useServerRestartForServer(server.id)
  const hasProfiles = server.profiles.length > 0
  useAutoPartCheck(server, open, onChange)
  const check = () => {
    setChecking(true)
    api.checkServer(server.id).then(checked => {
      onChange(checked)
      if (asksForKey(checked)) setAsking(true)
    }, showError).finally(() => setChecking(false))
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
        toneHint={serverToneHint(server, Boolean(restart))}
        title={<ServerTitle server={server} />}
        label={server.name}
        summary={<VisibleText text={serverSummary(server)} />}
        open={open}
        onOpenChange={onOpenChange}
        actions={(
          <div className="flex items-center gap-1">
            <Hint text={t('Connect again and see what the server has now')}>
              <Button size="xs" variant="outline" disabled={checking} onClick={check}>
                {checking ? <Spinner /> : <RefreshCwIcon />}
                {t('Check')}
              </Button>
            </Hint>
            <Menu>
              <MenuTrigger
                render={<IconButton label={t('More actions')} />}
              >
                <EllipsisIcon aria-hidden />
              </MenuTrigger>
              <MenuPopup align="end">
                <MenuItem hint={t('Change its name, address, login or key')} onClick={() => setEditing(true)}>
                  <PencilIcon aria-hidden />
                  {t('Edit server')}
                </MenuItem>
                <MenuItem variant="destructive" disabled={hasProfiles} onClick={() => setRemoving(true)}
                  hint={hasProfiles ? t('Delete the profiles on this server first') : t('The app forgets it; nothing on the server changes')}>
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
          onAddKey={() => setAsking(true)}
          onEdit={() => setEditing(true)}
          onRemove={() => setRemoving(true)}
        />
      </FoldRow>
      <EditServerDialog server={server} open={editing} onOpenChange={setEditing}
        onSaved={saved => { onEdited(saved); if (saved.health.state === 'unchecked') check() }} />
      <ServerKeyDialog server={asking ? server : null} onOpenChange={setAsking} onChange={onChange}
        onAdded={added => { setAsking(false); onChange(added) }} />
      <ConfirmDialog open={removing} title={<VisibleText text={t('Remove server «{name}»?', { name: server.name })} />}
        action={t('Remove server')} destructive onClose={() => setRemoving(false)} onConfirm={remove}>
        {t('The app forgets the server and its key. Nothing on the server is changed.')}
      </ConfirmDialog>
    </>
  )
}
