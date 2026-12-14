/* A server's «Connection»: directly, through an HTTP/SOCKS5 proxy, or through
   a WireGuard tunnel so the server sees the route's address, never this
   computer's. When the route fails, nothing to the server goes another way. */
import { useState, type ReactNode } from 'react'
import { FileKeyIcon, ServerIcon, WaypointsIcon } from 'lucide-react'

import { api, type ExitView, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { ProxyFields } from '~/shared/proxy-fields'
import { proxyFormOf, type ProxyForm } from '~/shared/proxy-form'

import { ROUTE_KINDS, routeHint, type RouteKind } from './route-words'

function routeKindOf(route: ExitView): RouteKind {
  if (route.kind === 'http' || route.kind === 'socks5' || route.kind === 'wireguard') return route.kind
  return 'system'
}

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
  const savedKind = routeKindOf(saved)
  const savedKey = `${server.id}\u0000${JSON.stringify(saved)}`
  const [shownFor, setShownFor] = useState(savedKey)
  const [kind, setKind] = useState<RouteKind>(savedKind)
  const [proxy, setProxy] = useState<ProxyForm>(() => proxyFormOf(saved))
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)

  if (shownFor !== savedKey) {
    setShownFor(savedKey)
    setKind(savedKind)
    setProxy(proxyFormOf(saved))
  }

  const save = (next: 'system' | 'http' | 'socks5') => {
    setBusy(true)
    setFailure(null)
    const route = next === 'system' ? { kind: next } : { kind: next, ...proxy }
    api.setServerRoute(server.id, route).then(s => {
      onChange(s)
      setProxy(p => ({ ...p, password: '' }))
    }, (e: unknown) => {
      setFailure(e)
      if (next === 'system') setKind(savedKind)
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
    if (next === 'system' && savedKind !== 'system') save(next)
  }

  return (
    <>
      <SettingsRow title={t('Connection')} icon={icon} description={routeHint(kind)}
        status={failure === null ? undefined : <FailureNote error={failure} />}
        control={
          <OptionSelect label={t('Connection')} className="w-56" value={kind}
            options={ROUTE_KINDS} disabled={busy} onChange={pick} />
        } />
      {kind === 'wireguard' ? (
        <WireGuardRouteRows route={saved} savedHere={savedKind === 'wireguard'} busy={busy} onChoose={chooseWireguard} />
      ) : kind !== 'system' ? (
        <>
          <ProxyFields kind={kind} value={proxy} onChange={setProxy} onKind={setKind} saved={saved} />
          <SettingsRow title="" control={
            <Button size="xs" variant="outline" disabled={busy || !proxy.endpoint.trim()} onClick={() => save(kind)}>
              {busy ? <Spinner /> : null}
              {t('Save')}
            </Button>
          } />
        </>
      ) : null}
    </>
  )
}
