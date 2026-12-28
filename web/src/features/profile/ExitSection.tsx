/* The profile's network exit: the one way its machine reaches the internet.
   A proxy is picked with the app's one proxy picker: one of the saved proxies
   or «Add new…» (a pasted line saved to the list); the exit then uses that
   saved proxy. Many at once are added in Settings → proxy list. An exit typed by hand
   before shows as «typed in» until another is picked. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { FileKeyIcon, GlobeIcon, RouteIcon, ServerIcon, WaypointsIcon } from 'lucide-react'

import { api, type ExitKind, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { EXIT_KINDS, exitLabel, exitTip } from '~/shared/profile-words'
import { useProxyLibrary } from '~/shared/proxy-library'
import { ProxyPicker } from '~/shared/proxy-pick'
import { TorExitWarning } from '~/shared/tor-exit-warning'
import { Button } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { ExitPinRow } from './ExitPinRow'
import { SshExitRows } from './SshExitRows'
import { TorExitRows } from './TorExitRows'
import { useRestartAsk } from './useRestartAsk'

/** The exit as the list shows it: HTTP and SOCKS5 are one «Proxy». */
type ShownKind = Exclude<ExitKind, 'http' | 'socks5'> | 'proxy'

function shownKind(kind: ExitKind): ShownKind {
  return kind === 'http' || kind === 'socks5' ? 'proxy' : kind
}

function exitKindOptions(): SelectOption<ShownKind>[] {
  const options: SelectOption<ShownKind>[] = []
  for (const kind of EXIT_KINDS) {
    if (kind === 'http') continue
    options.push(kind === 'socks5'
      ? { value: 'proxy', label: t('Proxy (HTTP / SOCKS5)'), tip: t('Goes out through a proxy server you have') }
      : { value: kind, label: exitLabel(kind), tip: exitTip(kind) })
  }
  return options
}

function WireGuardRows({ exit, savedHere, busy, onChoose, onPaste }: {
  exit: ProfileDetail['exitView']
  savedHere: boolean
  busy: boolean
  onChoose: () => void
  onPaste: (text: string) => Promise<boolean | void>
}) {
  return (
    <>
      <SettingsRow title={t('Server')} icon={<ServerIcon />}
        control={savedHere && exit.endpoint
          ? <Value mono><VisibleText text={exit.endpoint} /></Value>
          : <Value>{t('Not set')}</Value>} />
      <SettingsRow title={t('Address in the tunnel')} icon={<WaypointsIcon />}
        control={savedHere && exit.address
          ? <Value mono><VisibleText text={exit.address} /></Value>
          : <Value>{t('Not set')}</Value>} />
      <SettingsRow title={t('Configuration')} icon={<FileKeyIcon />}
        description={t('A WireGuard .conf file with one peer; its keys stay in anclav.')}
        control={
          <div className="flex items-center gap-1.5">
            <PasteWireGuardButton disabled={busy} onApply={onPaste} />
            <Button size="xs" variant="outline" disabled={busy} onClick={onChoose}>
              {busy ? <Spinner /> : null}
              {savedHere ? t('Replace…') : t('Choose…')}
            </Button>
          </div>
        } />
    </>
  )
}

type Work = () => Promise<ProfileDetail | null>
type ChangeOpts = {
  rollback?: () => void
  onDone?: (ok: boolean, error?: unknown) => void
}
type PendingChange = { work: Work; opts?: ChangeOpts }

function useExitSectionState(profile: ProfileDetail, onChange: (p: ProfileDetail) => void, onRestart?: () => void) {
  const exit = profile.exitView
  const savedKind = shownKind(exit.kind)
  const savedKey = `${profile.id}\u0000${JSON.stringify(exit)}`
  const [shownFor, setShownFor] = useState(savedKey)
  const [kind, setKind] = useState<ShownKind>(savedKind)
  if (shownFor !== savedKey) {
    setShownFor(savedKey)
    setKind(savedKind)
  }
  const library = useProxyLibrary(kind === 'proxy')
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const pendingPasteRef = useRef<{ resolve: (ok: boolean) => void; reject: (err: unknown) => void } | null>(null)

  useEffect(() => () => {
    pendingPasteRef.current?.resolve(false)
    pendingPasteRef.current = null
  }, [])

  const run = useCallback((work: Promise<ProfileDetail | null>, restart = false, opts?: ChangeOpts) => {
    setBusy(true)
    setFailure(null)
    work.then(p => {
      if (!p) {
        opts?.onDone?.(false)
        return
      }
      onChange(p)
      if (restart) onRestart?.()
      opts?.onDone?.(true)
    }, (e: unknown) => {
      setFailure(e)
      opts?.rollback?.()
      opts?.onDone?.(false, e)
    }).finally(() => setBusy(false))
  }, [onChange, onRestart])

  // A running machine takes another exit only when it starts again: the person
  // is asked first, and it restarts with it; «Cancel» changes nothing.
  const restart = useRestartAsk<PendingChange>({
    onRestart: pending => run(pending.work(), true, pending.opts),
    onCancel: () => {
      setKind(savedKind)
      const pending = pendingPasteRef.current
      pendingPasteRef.current = null
      pending?.resolve(false)
    },
  })
  const change = (work: Work, opts?: ChangeOpts) => {
    if (profile.state === 'running' && onRestart) restart.ask({ work, opts })
    else run(work(), false, opts)
  }
  const restartWarning = restart.dialog(t('The machine takes the new exit when it starts again. Projects are kept.'))

  // Changing the exit to Tor asks first (TorExitWarning); a profile already on Tor is not asked.
  const [askTor, setAskTor] = useState(false)
  const rollbackKind = () => setKind(savedKind)
  const apply = (next: ShownKind) => {
    setKind(next)
    if (next === 'none' || next === 'system') {
      change(() => api.setExit(profile.id, { kind: next }), { rollback: rollbackKind })
    } else if (next === 'tor') {
      change(
        () => api.setExit(profile.id, { kind: 'tor', bridges: exit.kind === 'tor' ? (exit.bridges ?? []) : [] }),
        { rollback: rollbackKind },
      )
    }
  }
  const pick = (next: ShownKind) => {
    if (next === 'tor' && exit.kind !== 'tor') setAskTor(true)
    else apply(next)
  }
  const torWarning = (
    <TorExitWarning open={askTor} onClose={() => setAskTor(false)} onConfirm={() => apply('tor')} />
  )
  const bindProxy = (proxyId: string) => {
    change(() => api.bindSavedProxy(profile.id, proxyId).then(p => {
      library.refresh()
      void api.checkProxies([proxyId], p.id).then(library.refresh, () => {})
      return p
    }))
  }
  const pasteWireguard = (text: string): Promise<boolean> => {
    if (profile.state === 'running' && onRestart) {
      return new Promise<boolean>((resolve, reject) => {
        pendingPasteRef.current?.resolve(false)
        pendingPasteRef.current = { resolve, reject }
        change(() => api.setWireguardExitText(profile.id, text), {
          onDone: (ok, err) => {
            const pending = pendingPasteRef.current
            pendingPasteRef.current = null
            if (!pending) return
            if (err !== undefined) pending.reject(err)
            else pending.resolve(ok)
          },
        })
      })
    }
    setBusy(true)
    setFailure(null)
    return api.setWireguardExitText(profile.id, text).then(
      p => { onChange(p); return true },
      (e: unknown) => { setFailure(e); throw e },
    ).finally(() => setBusy(false))
  }
  return {
    exit, kind, library, busy, failure, setFailure,
    change, pick, bindProxy, pasteWireguard, torWarning, restartWarning,
  }
}

export function ExitSection({ profile, onChange, onRestart }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onRestart?: () => void
}) {
  const {
    exit, kind, library, busy, failure, setFailure, change, pick, bindProxy, pasteWireguard, torWarning, restartWarning,
  } = useExitSectionState(profile, onChange, onRestart)
  const savedHere = shownKind(exit.kind) === kind
  const typed = savedHere && kind === 'proxy' && !exit.savedProxyId ? (exit.endpoint ?? null) : null

  return (
    <SettingsSection title={t('Network exit')} icon={<RouteIcon aria-hidden />}>
      <SettingsRow title={t('Exit')} icon={<GlobeIcon />} description={exitDescription(kind, profile.location)}
        status={failure === null ? undefined : <FailureNote error={failure} />}
        control={<OptionSelect label={t('Exit')} className="w-48" value={kind} options={exitKindOptions()} onChange={pick} />} />
      {kind !== 'none' ? <ExitPinRow profile={profile} disabled={busy} onChange={onChange} onFailure={setFailure} /> : null}
      {kind === 'proxy' ? (
        <SettingsRow title={t('Proxy')} icon={<WaypointsIcon />} status={busy ? <Spinner /> : undefined}>
          <ProxyPicker key={profile.id} proxies={library.proxies} value={savedHere ? (exit.savedProxyId ?? null) : null}
            typed={typed} profileId={profile.id} allowLocalDetect={profile.location === 'local'}
            disabled={busy} onAdded={library.add} onPick={p => bindProxy(p.id)} />
        </SettingsRow>
      ) : null}
      {kind === 'wireguard' ? (
        <WireGuardRows
          exit={exit}
          savedHere={savedHere}
          busy={busy}
          onChoose={() => change(() => api.chooseWireguard(profile.id))}
          onPaste={pasteWireguard}
        />
      ) : null}
      {kind === 'tor' ? (
        <TorExitRows
          profile={profile}
          savedHere={savedHere}
          busy={busy}
          onSaveBridges={bridges => change(() => api.setExit(profile.id, { kind: 'tor', bridges }))}
        />
      ) : null}
      {kind === 'ssh' ? (
        <SshExitRows
          profile={profile}
          busy={busy}
          failure={failure}
          onSave={input => change(() => api.setExit(profile.id, input))}
        />
      ) : null}
      {torWarning}
      {restartWarning}
    </SettingsSection>
  )
}

function exitDescription(kind: ShownKind, location: ProfileDetail['location']): string | undefined {
  if (kind === 'none') return t('Nothing leaves this machine until you pick an exit.')
  if (kind === 'tor') return t('All traffic and .onion addresses route through the embedded Tor network.')
  if (kind === 'ssh') return t('Traffic tunnels through an SSH server using an isolated local SOCKS5 forward.')
  if (kind === 'system') {
    return location === 'server'
      ? t("Sites see the server's IP address and its provider.")
      : t("Sites see this computer's IP address and its provider.")
  }
  return undefined
}

function Value({ mono = false, children }: { mono?: boolean; children: React.ReactNode }) {
  return <span className={mono ? 'font-mono text-xs text-muted-foreground' : 'text-xs text-muted-foreground'}>{children}</span>
}
