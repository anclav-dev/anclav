/* Settings → Servers (ADR 0019): one compact card of collapsible `FoldRow`
   rows matching `ProxyLibrarySection` (docs/DESIGN.md §13). A server's fold
   starts with its state in one plain line and at most one action (add the
   key, install), then its hosted profiles, route and reboot auto-start; the
   technical rest (system facts, fixes, the app's part, root onboarding, keys
   and the server's identity) is under a quiet «More». */
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  DownloadIcon, EllipsisIcon, LayersIcon, PencilIcon, PowerIcon, RefreshCwIcon, RouteIcon, ServerIcon, Trash2Icon,
} from 'lucide-react'

import { api, type DiscoveredSshHostView, type ServerView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { clampPage, pageCount, slicePage } from '~/shared/lib/pagination'

const SERVER_PAGE_SIZE = 5
import { useLoad } from '~/shared/lib/use-load'
import { ServerRestartBanner } from '~/shared/server-restart-banner'
import { useServerRestartForServer } from '~/shared/server-restarts-store'
import { consumeServerFocus } from '~/shared/server-update-nav'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { Hint } from '~/shared/ui/hint'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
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
import { useAutoPartCheck, useCheckAllServers } from './use-part-update'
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

function useDiscoveredServers() {
  const [discovered, setDiscovered] = useState<DiscoveredSshHostView[]>([])
  const [refreshing, setRefreshing] = useState(false)
  const seqRef = useRef(0)

  const refresh = useCallback((reportError = false) => {
    const seq = ++seqRef.current
    setRefreshing(true)
    api.discoverSshServers().then(
      hosts => { if (seqRef.current === seq) setDiscovered(hosts) },
      (e: unknown) => { if (seqRef.current === seq && reportError) showError(e) },
    ).finally(() => {
      if (seqRef.current === seq) setRefreshing(false)
    })
  }, [])

  useEffect(() => {
    const seq = ++seqRef.current
    api.discoverSshServers().then(
      hosts => { if (seqRef.current === seq) setDiscovered(hosts) },
      () => {},
    )
    return () => { seqRef.current += 1 }
  }, [])

  return { discovered, refreshing, refresh }
}

export function ServerSettings({ layoutReady = true }: { layoutReady?: boolean } = {}) {
  const { state, reload } = useLoad(() => api.listServers(), 'servers')
  const [changed, setChanged] = useState<ServerView[] | null>(null)
  const { discovered, refreshing: refreshingDiscovered, refresh: refreshDiscovered } = useDiscoveredServers()
  const [openId, setOpenId] = useState<string | null | undefined>(undefined)
  const [focusTarget] = useState<string | null>(() => consumeServerFocus())
  const [page, setPage] = useState<number | null>(null)
  const [adding, setAdding] = useState(false)
  const [prefill, setPrefill] = useState<DiscoveredSshHostView | null>(null)

  const list = changed ?? (state.status === 'ready' ? state.value : null)
  const focusIdx = focusTarget && list
    ? list.findIndex(s => s.id === focusTarget || s.name === focusTarget)
    : -1
  const autoOpenId = openId === undefined && focusIdx >= 0 && list ? (list[focusIdx]?.id ?? null) : null
  const activeOpenId = openId === undefined ? autoOpenId : openId
  const autoPage = page === null && focusIdx >= 0 ? Math.floor(focusIdx / SERVER_PAGE_SIZE) + 1 : 1
  const sliced = list ? slicePage(list, page ?? autoPage, SERVER_PAGE_SIZE) : null
  if (list && sliced && page !== null && page !== sliced.page) {
    setPage(sliced.page)
  }

  const put = (s: ServerView) => setChanged(prev => {
    const base = prev ?? (state.status === 'ready' ? state.value : [])
    return base.some(x => x.id === s.id) ? base.map(x => (x.id === s.id ? s : x)) : [...base, s]
  })
  const mergeChecked = useCallback((updatedById: Map<string, ServerView>) => {
    setChanged(prev => (prev ?? list ?? []).map(s => updatedById.get(s.id) ?? s))
  }, [list])
  const { checkingAll, checkAll: checkAllUpdates } = useCheckAllServers(list, mergeChecked)
  const onAdded = (s: ServerView) => {
    const base = list ?? []
    const existingIdx = base.findIndex(x => x.id === s.id)
    const targetIdx = existingIdx >= 0 ? existingIdx : base.length
    put(s)
    setOpenId(s.id)
    setPage(Math.floor(targetIdx / SERVER_PAGE_SIZE) + 1)
    refreshDiscovered(false)
  }
  const openAdd = (host: DiscoveredSshHostView | null) => { setPrefill(host); setAdding(true) }

  if (!list || !sliced) {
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
          headerAction={(
            <div className="flex items-center gap-1.5">
              {list.length > 0 ? (
                <Hint text={t('Check every server for a newer server part')}>
                  <Button size="xs" variant="ghost" disabled={checkingAll} onClick={() => { void checkAllUpdates() }}>
                    {checkingAll ? <Spinner /> : <RefreshCwIcon aria-hidden />}
                    {t('Check for updates')}
                  </Button>
                </Hint>
              ) : null}
              <Button size="xs" variant="outline" onClick={() => openAdd(null)}>{t('Add server')}</Button>
            </div>
          )}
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
            <ServerListBody list={list} sliced={sliced} activeOpenId={activeOpenId} onOpenId={setOpenId}
              onPage={next => { setOpenId(null); setPage(clampPage(next, sliced.totalPages)) }}
              onChange={put} onEdited={updated => { put(updated); refreshDiscovered(false) }}
              onRemoved={id => {
                setChanged(prev => (prev ?? list).filter(x => x.id !== id))
                if (activeOpenId === id) setOpenId(null)
                if (page === null && sliced.page > 1) {
                  setPage(clampPage(sliced.page, pageCount(Math.max(0, list.length - 1), SERVER_PAGE_SIZE)))
                }
                refreshDiscovered(false)
              }} />
          )}
        </SettingsSection>
      </Spotlight>
      <DiscoveredServersSection hosts={discovered} refreshing={refreshingDiscovered}
        onRefresh={() => refreshDiscovered(true)} onAdd={host => openAdd(host)} />
      <AddServerDialog open={adding} initial={prefill}
        onOpenChange={open => { setAdding(open); if (!open) setPrefill(null) }} onAdded={onAdded} />
    </>
  )
}

function ServerListBody({ list, sliced, activeOpenId, onOpenId, onPage, onChange, onEdited, onRemoved }: {
  list: ServerView[]
  sliced: ReturnType<typeof slicePage<ServerView>>
  activeOpenId: string | null
  onOpenId: (id: string | null) => void
  onPage: (page: number) => void
  onChange: (s: ServerView) => void
  onEdited: (s: ServerView) => void
  onRemoved: (id: string) => void
}) {
  const hasFooter = sliced.totalPages > 1
  return (
    <>
      <PaginatedBody divided active={hasFooter} isFullPage={sliced.items.length === SERVER_PAGE_SIZE}
        suspendLock={activeOpenId !== null} page={sliced.page} resetKey="servers">
        {sliced.items.map(s => (
          <ServerFoldRow key={s.id} server={s} open={activeOpenId === s.id} flushTop flushBottom={hasFooter}
            onOpenChange={open => onOpenId(open ? s.id : null)} onChange={onChange} onEdited={onEdited}
            onRemoved={() => onRemoved(s.id)} />
        ))}
      </PaginatedBody>
      <PaginationBar page={sliced.page} totalPages={sliced.totalPages} from={sliced.from} to={sliced.to}
        total={list.length} label={t('Server pages')} onPage={onPage} />
    </>
  )
}

function ServerTitle({ server }: { server: ServerView }) {
  const mode = serverStatus(server).mode
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      <VisibleText text={server.name} />
      {mode === 'direct' ? <Badge size="sm" variant="secondary">{t('Direct VPS')}</Badge> : null}
      {server.partUpdate ? <Badge size="sm" variant="warning">{t('Update available')}</Badge> : null}
    </span>
  )
}

function ServerFoldBody({ server, install, restart, hasProfiles, onChange, onAddKey, onEdit, onRemove }: {
  server: ServerView
  install: ReturnType<typeof useServerInstall>
  restart: ReturnType<typeof useServerRestartForServer>
  hasProfiles: boolean
  onChange: (s: ServerView) => void
  onAddKey: () => void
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
      <ServerStatusRow server={server} install={install} onAddKey={onAddKey} showUpdateAction={false} />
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

function ServerFoldRow({ server, open, flushTop, flushBottom, onOpenChange, onChange, onEdited, onRemoved }: {
  server: ServerView
  open: boolean
  flushTop: boolean
  flushBottom: boolean
  onOpenChange: (open: boolean) => void
  onChange: (s: ServerView) => void
  onEdited: (s: ServerView) => void
  onRemoved: () => void
}) {
  const [checking, setChecking] = useState(false)
  const [editing, setEditing] = useState(false)
  const [removing, setRemoving] = useState(false)
  const [asking, setAsking] = useState(false)
  const install = useServerInstall(server, onChange)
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
        summary={<VisibleText text={install.progress ?? serverSummary(server)} />}
        open={open}
        flushTop={flushTop}
        flushBottom={flushBottom}
        onOpenChange={onOpenChange}
        actions={(
          <div className="flex items-center gap-1">
            {server.partUpdate ? (
              <Hint text={t('Put this app’s version of the part on the server')}>
                <Button size="xs" variant="outline" disabled={install.busy !== null} onClick={() => install.run('install')}>
                  {install.busy === 'install' ? <Spinner /> : <DownloadIcon aria-hidden />}
                  {t('Update to {v}', { v: server.partUpdate })}
                </Button>
              </Hint>
            ) : null}
            <Hint text={t('Connect again and see what the server has now')}>
              <Button size="xs" variant="outline" disabled={checking || install.busy !== null} onClick={check}>
                {checking ? <Spinner /> : <RefreshCwIcon />}
                {t('Check')}
              </Button>
            </Hint>
            <Menu>
              <MenuTrigger render={<IconButton label={t('More actions')} />}>
                <EllipsisIcon aria-hidden />
              </MenuTrigger>
              <MenuPopup align="end">
                <MenuItem hint={t('Change its name, address, login or key')} onClick={() => setEditing(true)}>
                  <PencilIcon aria-hidden />{t('Edit server')}
                </MenuItem>
                <MenuItem variant="destructive" disabled={hasProfiles} onClick={() => setRemoving(true)}
                  hint={hasProfiles ? t('Delete the profiles on this server first') : t('The app forgets it; nothing on the server changes')}>
                  <Trash2Icon aria-hidden />{t('Remove server')}
                </MenuItem>
              </MenuPopup>
            </Menu>
          </div>
        )}
      >
        <ServerFoldBody server={server} install={install} restart={restart} hasProfiles={hasProfiles}
          onChange={onChange} onAddKey={() => setAsking(true)} onEdit={() => setEditing(true)}
          onRemove={() => setRemoving(true)} />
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
