/* A server's «Connection»: directly, through the app's own Tor client, a
   proxy from the person's list, a WireGuard tunnel, or another of their
   servers — so the server sees the route's address, never this computer's.
   Only the chosen way's fields show. When the route fails, nothing to the
   server goes another way. */
import { useState, type ReactNode } from 'react'
import { FileKeyIcon, ServerIcon, WaypointsIcon } from 'lucide-react'

import { api, type ExitView, type RouteInput, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { libraryProxyOf, useProxyLibrary } from '~/shared/proxy-library'
import { ProxyPicker } from '~/shared/proxy-pick'
import { Button } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { ViaSelect } from './route-choices'
import { useViaServers } from './route-sources'
import { routeHint, routeKindOf, routeKindOptions, type RouteKind } from './route-words'

function WireGuardRouteRows({ route, savedHere, busy, onChoose }: {
  route: ExitView
  savedHere: boolean
  busy: boolean
  onChoose: () => void
}) {
  return (
    <>
      <SettingsRow title={t('Server')} icon={<ServerIcon />}
        control={savedHere && route.endpoint ? (
          <span className="font-mono text-xs text-muted-foreground"><VisibleText text={route.endpoint} /></span>
        ) : (
          <span className="text-xs text-muted-foreground">{t('Not set')}</span>
        )} />
      <SettingsRow title={t('Address in the tunnel')} icon={<WaypointsIcon />}
        control={savedHere && route.address ? (
          <span className="font-mono text-xs text-muted-foreground"><VisibleText text={route.address} /></span>
        ) : (
          <span className="text-xs text-muted-foreground">{t('Not set')}</span>
        )} />
      <SettingsRow title={t('Configuration')} icon={<FileKeyIcon />}
        description={t('A WireGuard .conf file with one peer; its keys stay in anclav.')}
        control={
          <Button size="xs" variant="outline" disabled={busy} onClick={onChoose}>
            {busy ? <Spinner /> : null}
            {savedHere ? t('Replace…') : t('Choose…')}
          </Button>
        } />
    </>
  )
}

export function RouteRows({ server, onChange, icon }: {
  server: ServerView
  onChange: (s: ServerView) => void
  icon: ReactNode
}) {
  const saved = server.route
  const savedKind = routeKindOf(server)
  const savedKey = `${server.id}\u0000${server.via ?? ''}\u0000${JSON.stringify(saved)}`
  const [shownFor, setShownFor] = useState(savedKey)
  const [kind, setKind] = useState<RouteKind>(savedKind)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const library = useProxyLibrary(kind === 'proxy')
  const others = useViaServers(kind === 'server', server.id)

  if (shownFor !== savedKey) {
    setShownFor(savedKey)
    setKind(savedKind)
  }

  const save = (route: RouteInput) => {
    setBusy(true)
    setFailure(null)
    api.setServerRoute(server.id, route).then(onChange, (e: unknown) => {
      setFailure(e)
      if (route.kind === 'system' || route.kind === 'tor') setKind(savedKind)
    }).finally(() => setBusy(false))
  }
  const chooseWireguard = () => {
    setBusy(true)
    setFailure(null)
    api.chooseServerWireguard(server.id).then(s => {
      if (s) onChange(s)
    }, (e: unknown) => setFailure(e)).finally(() => setBusy(false))
  }
  const pick = (next: RouteKind) => {
    if (busy) return
    setKind(next)
    setFailure(null)
    if ((next === 'system' || next === 'tor') && savedKind !== next) save({ kind: next })
  }

  return (
    <>
      <SettingsRow title={t('Connection')} icon={icon} description={routeHint(kind)}
        status={failure === null ? undefined : <FailureNote error={failure} />}
        control={
          <OptionSelect label={t('Connection')} className="w-56" value={kind}
            options={routeKindOptions(kind)} disabled={busy} onChange={pick} />
        } />
      {kind === 'wireguard' ? (
        <WireGuardRouteRows route={saved} savedHere={savedKind === 'wireguard'} busy={busy} onChoose={chooseWireguard} />
      ) : kind === 'proxy' ? (
        <ProxyRouteRow route={savedKind === 'proxy' ? saved : null} library={library} busy={busy}
          onPick={proxyId => save({ kind: 'saved', proxyId })} />
      ) : kind === 'server' ? (
        <SettingsRow title={t('Through server')} icon={<ServerIcon />}
          control={
            <ViaSelect servers={others} value={savedKind === 'server' ? (server.via ?? '') : ''} disabled={busy}
              onPick={serverId => save({ kind: 'server', serverId })} />
          } />
      ) : null}
    </>
  )
}

/** The proxy from the list (picking one saves it), with the app's one picker. */
function ProxyRouteRow({ route, library, busy, onPick }: {
  /** The server's route when it is a proxy now. */
  route: ExitView | null
  library: ReturnType<typeof useProxyLibrary>
  busy: boolean
  onPick: (proxyId: string) => void
}) {
  const matched = route && library.proxies ? libraryProxyOf(route, library.proxies) : null
  const typed = route && !matched && library.proxies ? (route.endpoint ?? null) : null
  return (
    <SettingsRow title={t('Proxy')} icon={<WaypointsIcon />} status={busy ? <Spinner /> : undefined}>
      <ProxyPicker proxies={library.proxies} value={matched} typed={typed} forEntryHop disabled={busy}
        onAdded={library.add} onPick={p => onPick(p.id)} />
    </SettingsRow>
  )
}
