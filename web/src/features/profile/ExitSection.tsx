/* The profile's network exit: the one way its machine reaches the internet.
   A smart quick-paste & saved-proxy bar sits AT THE VERY TOP, before choosing
   the exit type: pasting 1 line auto-detects scheme/credentials and saves +
   binds a shared proxy; pasting 2+ lines opens compact Bulk Import; focusing
   empty shows saved proxies and «Import list…». */
import { useCallback, useEffect, useRef, useState } from 'react'
import { FileKeyIcon, GlobeIcon, RouteIcon, ServerIcon, WaypointsIcon } from 'lucide-react'

import {
  api, type ExitKind, type ProfileDetail, type ProxyLineParts, type SavedProxyView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { EXIT_KINDS, exitLabel } from '~/shared/profile-words'
import { BulkImportDialog } from '~/shared/proxy-bulk-import'
import { ProxyFields } from '~/shared/proxy-fields'
import { proxyFormOf, type ProxyForm } from '~/shared/proxy-form'
import { ProxyQuickBar } from '~/shared/proxy-picker'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { ExitPinRow } from './ExitPinRow'
import { SshExitRows } from './SshExitRows'
import { TorExitRows } from './TorExitRows'

function exitKindOptions(): SelectOption<ExitKind>[] {
  return EXIT_KINDS.map(value => ({ value, label: exitLabel(value) }))
}

function WireGuardRows({ exit, savedHere, busy, onChoose, onPaste }: {
  exit: ProfileDetail['exitView']
  savedHere: boolean
  busy: boolean
  onChoose: () => void
  onPaste: (text: string) => Promise<void>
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

function isAutoSavableProxy(kind: ExitKind, form: ProxyForm, saved: ProfileDetail['exitView']): boolean {
  if (kind !== 'http' && kind !== 'socks5') return false
  const endpoint = form.endpoint.trim()
  if (!/^.+:\d{1,5}$/.test(endpoint)) return false
  const user = form.user.trim()
  const keepsPassword = saved.hasPassword && user === (saved.user ?? '')
  if (user && !form.password && !keepsPassword) return false
  return kind !== saved.kind
    || endpoint !== (saved.endpoint ?? '')
    || user !== (saved.user ?? '')
    || form.password !== ''
    || (kind === 'socks5' && form.names !== (saved.names ?? 'proxy'))
}

function useSavedProxies(profileId: string) {
  const [savedProxies, setSavedProxies] = useState<SavedProxyView[]>([])
  const refreshLibrary = useCallback(() => {
    void api.listProxies().then(setSavedProxies, () => {})
  }, [])
  useEffect(() => {
    refreshLibrary()
    return api.onProxyCheck(ev => {
      setSavedProxies(prev => prev.map(p => (p.id === ev.id ? { ...p, lastCheck: ev.check } : p)))
    })
  }, [profileId, refreshLibrary])
  return { savedProxies, refreshLibrary }
}

function useExitSectionState(profile: ProfileDetail, onChange: (p: ProfileDetail) => void) {
  const exit = profile.exitView
  const saved = `${profile.id}\u0000${JSON.stringify(exit)}`
  const [kind, setKind] = useState<ExitKind>(exit.kind)
  const [shownFor, setShownFor] = useState(saved)
  const [proxy, setProxy] = useState<ProxyForm>(() => proxyFormOf(exit))
  const { savedProxies, refreshLibrary } = useSavedProxies(profile.id)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const [changedRunningId, setChangedRunningId] = useState<string | null>(null)
  const lastCommittedRef = useRef('')

  if (shownFor !== saved) {
    setShownFor(saved)
    setKind(exit.kind)
    setProxy(proxyFormOf(exit))
  }
  if (changedRunningId !== null && (profile.state !== 'running' || changedRunningId !== profile.id)) {
    setChangedRunningId(null)
  }

  const run = useCallback((work: Promise<ProfileDetail | null>, after?: (p: ProfileDetail) => void) => {
    setBusy(true)
    setFailure(null)
    const wasRunning = profile.state === 'running'
    work.then(p => {
      if (p) {
        if (wasRunning) setChangedRunningId(profile.id)
        onChange(p)
        after?.(p)
      }
    }, (e: unknown) => setFailure(e)).finally(() => setBusy(false))
  }, [profile.id, profile.state, onChange])

  const afterProxySave = useCallback((p: ProfileDetail) => {
    setProxy(curr => ({ ...curr, password: '' }))
    refreshLibrary()
    if (p.exitView.savedProxyId) void api.checkProxies([p.exitView.savedProxyId]).then(refreshLibrary, () => {})
  }, [refreshLibrary])

  const commitProxy = useCallback((nextKind: ExitKind = kind, nextForm: ProxyForm = proxy) => {
    if (nextKind !== 'http' && nextKind !== 'socks5') return
    if (!isAutoSavableProxy(nextKind, nextForm, exit)) return
    const sig = `${profile.id}:${nextKind}:${nextForm.endpoint.trim()}:${nextForm.user.trim()}:${nextForm.password}:${nextForm.names}`
    if (lastCommittedRef.current === sig) return
    lastCommittedRef.current = sig
    run(
      api.setExit(profile.id, {
        kind: nextKind, endpoint: nextForm.endpoint.trim(), user: nextForm.user.trim(),
        password: nextForm.password, names: nextForm.names,
      }),
      afterProxySave,
    )
  }, [kind, proxy, exit, profile.id, run, afterProxySave])

  // Debounced auto-save for typed proxy edits (blur / Enter / dropdown still save immediately).
  useEffect(() => {
    if (!isAutoSavableProxy(kind, proxy, exit)) return
    const timer = window.setTimeout(() => commitProxy(kind, proxy), 600)
    return () => window.clearTimeout(timer)
  }, [kind, proxy, exit, commitProxy])

  const pick = (next: ExitKind) => {
    setKind(next)
    if (next === 'none' || next === 'system') run(api.setExit(profile.id, { kind: next }), refreshLibrary)
    else if (next === 'tor') run(api.setExit(profile.id, { kind: 'tor', bridges: exit.kind === 'tor' ? (exit.bridges ?? []) : [] }), refreshLibrary)
    else commitProxy(next, proxy)
  }
  const pasteSingle = async (parts: ProxyLineParts): Promise<boolean> => {
    const nextKind = parts.kind ?? (kind === 'http' ? 'http' : 'socks5')
    setKind(nextKind)
    setProxy(curr => ({ ...curr, endpoint: parts.endpoint, user: parts.user ?? '', password: parts.password ?? '' }))
    if (parts.user && !parts.password) return false
    setBusy(true)
    setFailure(null)
    try {
      const wasRunning = profile.state === 'running'
      const updated = await api.setExit(profile.id, {
        kind: nextKind, endpoint: parts.endpoint, user: parts.user ?? '', password: parts.password ?? '', names: proxy.names,
      })
      if (wasRunning) setChangedRunningId(profile.id)
      onChange(updated)
      afterProxySave(updated)
      return true
    } finally {
      setBusy(false)
    }
  }
  const pasteWireguard = async (text: string) => {
    setBusy(true)
    setFailure(null)
    const wasRunning = profile.state === 'running'
    try {
      const updated = await api.setWireguardExitText(profile.id, text)
      if (wasRunning) setChangedRunningId(profile.id)
      onChange(updated)
      refreshLibrary()
    } catch (e: unknown) {
      setFailure(e)
      throw e
    } finally {
      setBusy(false)
    }
  }
  return {
    exit, kind, setKind, proxy, setProxy, savedProxies, busy, failure, setFailure,
    restartNeeded: profile.state === 'running' && (profile.exitChanged || changedRunningId === profile.id),
    refreshLibrary, run, pick, commitProxy, pasteSingle, pasteWireguard,
  }
}

export function ExitSection({ profile, onChange, onRestart }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onRestart?: () => void
}) {
  const {
    exit, kind, setKind, proxy, setProxy, savedProxies, busy, failure, setFailure,
    restartNeeded, refreshLibrary, run, pick, commitProxy, pasteSingle, pasteWireguard,
  } = useExitSectionState(profile, onChange)
  const [bulkOpen, setBulkOpen] = useState(false)
  const [bulkInitial, setBulkInitial] = useState('')
  const isProxy = kind === 'socks5' || kind === 'http'
  const savedHere = exit.kind === kind

  return (
    <SettingsSection title={t('Network exit')} icon={<RouteIcon aria-hidden />}>
      <ProxyQuickBar proxies={savedProxies} activeId={exit.savedProxyId} disabled={busy}
        onPickSaved={p => run(api.bindSavedProxy(profile.id, p.id), refreshLibrary)}
        onPasteSingle={pasteSingle}
        onPasteBulk={text => { setBulkInitial(text); setBulkOpen(true) }}
        onOpenImport={() => { setBulkInitial(''); setBulkOpen(true) }} />
      <SettingsRow title={t('Exit')} icon={<GlobeIcon />} description={exitDescription(kind, profile.location)}
        status={failure === null ? undefined : <FailureNote error={failure} />}
        control={<OptionSelect label={t('Exit')} className="w-48" value={kind} options={exitKindOptions()} onChange={pick} />} />
      {kind !== 'none' ? <ExitPinRow profile={profile} disabled={busy} onChange={onChange} onFailure={setFailure} /> : null}
      {isProxy ? (
        <ProxyFields
          kind={kind}
          value={proxy}
          onChange={setProxy}
          onKind={setKind}
          onCommit={next => commitProxy(kind, next)}
          saved={exit}
          hidePasteRow
          onCopySavedPassword={() => api.copyProxyPassword({ kind: 'profile', profileId: profile.id })}
        />
      ) : null}
      {kind === 'wireguard' ? (
        <WireGuardRows
          exit={exit}
          savedHere={savedHere}
          busy={busy}
          onChoose={() => run(api.chooseWireguard(profile.id), refreshLibrary)}
          onPaste={pasteWireguard}
        />
      ) : null}
      {kind === 'tor' ? (
        <TorExitRows
          profile={profile}
          savedHere={savedHere}
          busy={busy}
          onSaveBridges={bridges => run(api.setExit(profile.id, { kind: 'tor', bridges }), refreshLibrary)}
        />
      ) : null}
      {kind === 'ssh' ? (
        <SshExitRows
          profile={profile}
          busy={busy}
          onSave={input => run(api.setExit(profile.id, input), refreshLibrary)}
        />
      ) : null}
      {restartNeeded ? (
        <SettingsNote>
          <span className="flex flex-wrap items-center gap-x-2 text-xs text-warning-foreground">
            <span>{t('Restart the machine to apply')}</span>
            {onRestart ? <InlineButton onClick={onRestart}>{t('Restart now')}</InlineButton> : null}
          </span>
        </SettingsNote>
      ) : null}
      <BulkImportDialog open={bulkOpen} onOpenChange={setBulkOpen} initialText={bulkInitial}
        defaultKind={kind === 'http' ? 'http' : 'socks5'}
        onImported={added => {
          refreshLibrary()
          if (added.length > 0 && exit.kind === 'none') {
            run(api.bindSavedProxy(profile.id, added[0].id), refreshLibrary)
          }
        }} />
    </SettingsSection>
  )
}

function exitDescription(kind: ExitKind, location: ProfileDetail['location']): string | undefined {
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
