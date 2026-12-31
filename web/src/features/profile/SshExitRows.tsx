/* Native SSH Proxy exit configuration rows for Profile -> Network (`ExitSection.tsx`).
   Supports prefill from saved Remote Servers (keys stay inside Rust), manual
   PEM/OpenSSH paste or file picker, optional passphrase, DNS resolution mode
   (tunnel by default), and explicit TOFU host-key verification. */
import { type Dispatch, type SetStateAction, useEffect, useState } from 'react'
import {
  FileKey2Icon, FolderOpenIcon, KeyRoundIcon, NetworkIcon, ServerIcon, ShieldCheckIcon, UserRoundIcon,
} from 'lucide-react'

import {
  api, errorMessage, type ExitInput, type ProfileDetail, type ProxyNames, type ServerView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { visibleText } from '~/shared/lib/hidden-chars'
import { SshJumpFields, TargetHostKey } from '~/shared/ssh-jump-fields'
import { SshHostKeyStatus } from '~/shared/ssh-host-key-box'
import {
  applyProbedHostKey, applyServerPrefill, changeTargetKey, jumpForProbe, buildSshExitInput, isSshExitFormDirty, isSshExitFormValid,
  isSshHostKeyVerified, keepsSavedSshKey, keepsSavedSshPassphrase, parseSshPort, sshEndpointKey, sshExitFormOf,
  trustProbedHostKey, updateSshHost, updateSshPort, updateSshPrivateKey, updateSshUser, withSshKeyFile, isExpiredKeyPick, withoutKeyPick, routedServerOf, type RoutedServer, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsFooter, SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

function dnsOptions(): SelectOption<ProxyNames>[] {
  return [
    { value: 'proxy', label: t('Resolve via SSH tunnel'), tip: t('Site names are looked up on your server; your provider doesn\'t see them') },
    { value: 'host', label: t('Resolve locally'), tip: t('Faster, but your provider sees the names of the sites') },
  ]
}

function dnsHint(names: ProxyNames): string {
  return names === 'proxy'
    ? t('Site names resolve through the SSH tunnel so your local DNS and ISP do not see visited domains.')
    : t('This computer looks the sites up: faster, but its DNS sees the site names.')
}

function SavedServerPrefillRow({ servers, busy, prefilling, selectedId, onPick }: {
  servers: readonly ServerView[]
  busy: boolean
  prefilling: boolean
  selectedId: string
  onPick: (serverId: string) => void
}) {
  if (servers.length === 0) return null
  const options: SelectOption<string>[] = [
    { value: '', label: t('Choose a saved server…'), disabled: true },
    ...servers.map(s => ({ value: s.id, label: s.name, detail: `${s.user}@${s.host}:${s.port}` })),
  ]
  return (
    <SettingsRow title={t('Fill from saved server')} icon={<ServerIcon />}
      description={t('Copies host, user, and pinned host key; the server’s private key stays inside anclav.')}
      control={(
        <div className="flex items-center gap-2">
          {prefilling ? <Spinner size="xs" /> : null}
          <OptionSelect label={t('Fill from saved server')} className="w-64" value={selectedId}
            options={options} disabled={busy || prefilling} onChange={onPick} />
        </div>
      )} />
  )
}

function SshEndpointRows({ form, busy, probing, onHost, onPort, onUser }: {
  form: SshExitFormState
  busy: boolean
  /** Host and port stay fixed while their host key is being fetched. */
  probing: boolean
  onHost: (host: string) => void
  onPort: (port: string) => void
  onUser: (user: string) => void
}) {
  return (
    <>
      <SettingsRow title={t('Host')} icon={<ServerIcon />}
        control={(
          <div className="flex items-center gap-2">
            <Input font="mono" aria-label={t('Host')} placeholder="203.0.113.10" className="w-44"
              value={form.host} disabled={busy || probing} onChange={e => onHost(e.currentTarget.value)} />
            <Input font="mono" inputMode="numeric" aria-label={t('Port')} placeholder="22" className="w-20"
              value={form.port} disabled={busy || probing} onChange={e => onPort(e.currentTarget.value)} />
          </div>
        )} />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={(
          <Input font="mono" aria-label={t('User')} placeholder="ubuntu" className="w-64"
            value={form.user} disabled={busy} onChange={e => onUser(e.currentTarget.value)} />
        )} />
    </>
  )
}

function SshPrivateKeyRow({ form, keepsSaved, busy, pickingFile, onPrivateKey, onPickFile }: {
  form: SshExitFormState
  keepsSaved: boolean
  busy: boolean
  pickingFile: boolean
  onPrivateKey: (text: string) => void
  onPickFile: () => void
}) {
  const placeholder = form.fromServerId
    ? t('A key for tunnels only is made on save (paste to replace)')
    : form.pickedKey ? t('Key loaded from {file} (paste to replace)', { file: visibleText(form.pickedKey.label) })
    : keepsSaved ? t('Saved key kept (paste to replace)') : '-----BEGIN OPENSSH PRIVATE KEY-----'

  return (
    <div className="flex flex-col gap-2 px-3 py-3 sm:px-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-xs font-medium text-foreground">
          <FileKey2Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          <span>{t('Private key')}</span>
        </div>
        <Button size="xs" variant="outline" disabled={busy || pickingFile} onClick={onPickFile}>
          {pickingFile ? <Spinner size="xs" /> : <FolderOpenIcon aria-hidden />}
          {t('Load from file')}
        </Button>
      </div>
      {form.fromServerId && form.fromServerName ? (
        <Badge variant="quiet" className="max-w-full self-start">
          <span className="truncate">
            <VisibleText text={t('A new key for tunnels only will be allowed on {server}', { server: form.fromServerName })} />
          </span>
        </Badge>
      ) : null}
      <Textarea size="sm" rows={3} className="font-mono text-xs" aria-label={t('Private key')}
        placeholder={placeholder} value={form.privateKey} disabled={busy}
        onChange={e => onPrivateKey(e.currentTarget.value)} />
    </div>
  )
}

function SshPassphraseRow({ form, keepsPass, busy, setForm }: {
  form: SshExitFormState
  keepsPass: boolean
  busy: boolean
  setForm: Dispatch<SetStateAction<SshExitFormState>>
}) {
  const description = form.clearPassphrase
    ? t('Saved passphrase will be cleared on save.')
    : keepsPass ? t('Saved passphrase kept') : undefined
  return (
    <SettingsRow title={t('Passphrase (optional)')} icon={<KeyRoundIcon />} description={description}
      control={(
        <div className="flex items-center gap-1.5">
          <PasswordInput aria-label={t('Passphrase (optional)')} className="w-56" autoComplete="off"
            placeholder={keepsPass ? t('Saved passphrase kept') : t('Optional')}
            showLabel={t('Show the passphrase')} hideLabel={t('Hide the passphrase')}
            value={form.passphrase} disabled={busy}
            onChange={e => setForm(curr => ({ ...curr, passphrase: e.currentTarget.value, clearPassphrase: false }))} />
          {keepsPass ? (
            <Button size="xs" variant="ghost" disabled={busy}
              onClick={() => setForm(curr => ({ ...curr, passphrase: '', clearPassphrase: true }))}>
              {t('Clear')}
            </Button>
          ) : form.clearPassphrase ? (
            <Button size="xs" variant="ghost" disabled={busy}
              onClick={() => setForm(curr => ({ ...curr, clearPassphrase: false }))}>
              {t('Keep')}
            </Button>
          ) : null}
        </div>
      )} />
  )
}

function useSshExitRowsState(profile: ProfileDetail, failure: unknown) {
  const syncKey = `${profile.id}\u0000${JSON.stringify(profile.exitView)}`
  const [syncedFor, setSyncedFor] = useState(syncKey)
  const [form, setForm] = useState<SshExitFormState>(() => sshExitFormOf(profile.exitView))
  const [servers, setServers] = useState<ServerView[]>([])
  const targetKey = form.suppliedKey ?? ''
  const manual = Boolean(profile.location === 'server' && form.jump)
  const [probing, setProbing] = useState(false)
  const [prefilling, setPrefilling] = useState(false)
  const [pickingFile, setPickingFile] = useState(false)
  const [probeError, setProbeError] = useState('')
  const [routed, setRouted] = useState<RoutedServer | null>(null)
  const [matchNote, setMatchNote] = useState(false)
  const [askLocalDns, setAskLocalDns] = useState(false)

  if (syncedFor !== syncKey) {
    setSyncedFor(syncKey)
    setForm(sshExitFormOf(profile.exitView))
    setProbeError('')
    setRouted(null)
    setMatchNote(false)
  }
  // A save refused because the picked key file expired: ask for the file again.
  const [seenFailure, setSeenFailure] = useState<unknown>(null)
  if (failure !== seenFailure) {
    setSeenFailure(failure)
    if (isExpiredKeyPick(failure)) setForm(withoutKeyPick)
  }

  useEffect(() => {
    let alive = true
    void api.listServers().then(list => { if (alive) setServers(list) }, () => {})
    return () => { alive = false }
  }, [])

  const pickServer = async (serverId: string) => {
    if (!serverId || prefilling) return
    setPrefilling(true)
    setProbeError('')
    setRouted(null)
    setMatchNote(false)
    try {
      const prefill = await api.serverSshExitPrefill(serverId)
      const serverName = servers.find(s => s.id === serverId)?.name ?? prefill.host
      setForm(curr => applyServerPrefill(curr, prefill, serverName))
    } catch (e: unknown) {
      setProbeError(errorMessage(e))
    } finally {
      setPrefilling(false)
    }
  }

  const pickKeyFile = async () => {
    if (pickingFile) return
    setPickingFile(true)
    setProbeError('')
    try {
      const picked = await api.pickSshExitKeyFile()
      if (picked !== null) setForm(curr => withSshKeyFile(curr, picked))
    } catch (e: unknown) {
      setProbeError(errorMessage(e))
    } finally {
      setPickingFile(false)
    }
  }

  const probeHostKey = async () => {
    const port = parseSshPort(form.port)
    const jump = jumpForProbe(form, profile.exitView)
    if (!form.host.trim() || port === null || probing || jump === null) return
    if (manual && !targetKey.trim()) return
    const snapshot = form
    const probedFor = sshEndpointKey(snapshot.host, port)
    setProbing(true)
    setProbeError('')
    setRouted(null)
    setMatchNote(false)
    try {
      const probed = await api.probeSshExitHostKey(snapshot.host.trim(), port, { profileId: profile.id, ...(jump ? { jump } : {}), ...(manual ? { suppliedKey: targetKey.trim() } : {}) })
      const { alreadyMatched } = applyProbedHostKey(snapshot, probed, probedFor)
      setMatchNote(alreadyMatched)
      setForm(curr => (curr.jump !== snapshot.jump || curr.suppliedKey !== snapshot.suppliedKey
        ? curr
        : applyProbedHostKey(curr, probed, probedFor).form))
    } catch (e: unknown) {
      setRouted(routedServerOf(e))
      setProbeError(errorMessage(e))
    } finally {
      setProbing(false)
    }
  }

  return {
    form, setForm, servers, probing, manual, targetKey, prefilling, pickingFile, probeError, setProbeError, routed, setRouted,
    matchNote, setMatchNote, askLocalDns, setAskLocalDns, pickServer, pickKeyFile, probeHostKey,
  }
}

export function SshExitRows({ profile, busy, failure, onSave }: {
  profile: ProfileDetail
  busy: boolean
  /** The section's last failure: an expired key pick clears the pick. */
  failure: unknown
  onSave: (input: ExitInput) => void
}) {
  const st = useSshExitRowsState(profile, failure)
  const saved = profile.exitView
  const canProbe = jumpForProbe(st.form, saved) !== null && Boolean(st.form.host.trim() && parseSshPort(st.form.port) !== null)
  const verified = isSshHostKeyVerified(st.form)
  const valid = isSshExitFormValid(st.form, saved)
  const dirty = isSshExitFormDirty(st.form, saved)
  const clearTargetStatus = () => { st.setProbeError(''); st.setRouted(null); st.setMatchNote(false) }
  const onJumpChange: Dispatch<SetStateAction<SshExitFormState>> = next => {
    clearTargetStatus()
    st.setForm(next)
  }

  return (
    <>
      <SshJumpFields key={profile.id} profileId={profile.id} form={st.form} saved={saved} onChange={onJumpChange}
        busy={busy || st.probing || st.prefilling} />
      <SavedServerPrefillRow servers={st.form.jump ? [] : st.servers} busy={busy} prefilling={st.prefilling}
        selectedId={st.form.fromServerId ?? ''} onPick={id => { void st.pickServer(id) }} />
      <SshEndpointRows form={st.form} busy={busy} probing={st.probing}
        onHost={host => { clearTargetStatus(); st.setForm(c => updateSshHost(c, host)) }}
        onPort={port => { clearTargetStatus(); st.setForm(c => updateSshPort(c, port)) }}
        onUser={user => st.setForm(c => updateSshUser(c, user))} />
      <SshPrivateKeyRow form={st.form} keepsSaved={keepsSavedSshKey(st.form, saved)} busy={busy}
        pickingFile={st.pickingFile}
        onPrivateKey={text => st.setForm(c => updateSshPrivateKey(c, text))}
        onPickFile={() => { void st.pickKeyFile() }} />
      <SshPassphraseRow form={st.form} keepsPass={keepsSavedSshPassphrase(st.form, saved)} busy={busy} setForm={st.setForm} />
      <SettingsRow title={t('DNS resolution')} icon={<NetworkIcon />} description={dnsHint(st.form.names)}
        control={(
          <OptionSelect label={t('DNS resolution')} className="w-52" value={st.form.names} options={dnsOptions()}
            disabled={busy}
            onChange={names => (names === 'host' ? st.setAskLocalDns(true) : st.setForm(c => ({ ...c, names })))} />
        )} />
      {st.manual ? (
        <TargetHostKey value={st.targetKey} disabled={busy || st.probing}
          onChange={value => { clearTargetStatus(); st.setForm(c => changeTargetKey(c, value)) }} />
      ) : null}
      <SettingsRow title={t('Host key')} icon={<ShieldCheckIcon />}
        status={(
          <SshHostKeyStatus form={st.form} error={st.probeError} matchNote={st.matchNote} disabled={busy}
            routed={st.routed} onUseServer={id => { void st.pickServer(id) }}
            onTrust={() => { st.setMatchNote(false); st.setForm(c => trustProbedHostKey(c)) }} />
        )}
        control={(
          <Button size="xs" variant="outline" disabled={busy || st.probing || !canProbe || (st.manual && !st.targetKey.trim())}
            onClick={() => { void st.probeHostKey() }}>
            {st.probing ? <Spinner size="xs" /> : null}
            {verified ? t('Re-verify') : t('Verify host key')}
          </Button>
        )} />
      <SettingsFooter>
        {!verified && canProbe ? (
          <span className="text-2xs text-muted-foreground">{t('Verify and trust the host key before saving.')}</span>
        ) : null}
        <Button size="xs" className="ms-auto" disabled={busy || !valid || !dirty}
          onClick={() => { const p = buildSshExitInput(st.form, saved); if (p) onSave(p) }}>
          {busy ? <Spinner size="xs" /> : null}
          {t('Save')}
        </Button>
      </SettingsFooter>
      <ConfirmDialog open={st.askLocalDns} destructive title={t('Look the site names up on this computer?')}
        cancel={t('Keep via SSH tunnel')} action={t('Switch anyway')}
        onClose={() => st.setAskLocalDns(false)}
        onConfirm={() => st.setForm(c => ({ ...c, names: 'host' }))}>
        {t('Visited domains leak to your local DNS and ISP instead of staying inside the SSH tunnel.')}
      </ConfirmDialog>
    </>
  )
}
