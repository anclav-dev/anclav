/* Shared entry hop controls for Settings → Network and Profile → Network (ADR 0029).
   Hides this computer's real IP from the exit proxy provider, strictly fail-closed. */
import { type Dispatch, type SetStateAction, useEffect, useState } from 'react'
import { FileKey2Icon, GlobeIcon, KeyRoundIcon, ServerIcon, ShieldIcon, UserRoundIcon } from 'lucide-react'

import { api, type EntryRouteView, type ServerView } from './api'
import { DEFAULT_TOR_PORT, parseTorPort, type EntryDraft } from './entry-form'
import { t } from './i18n'
import { Button } from './ui/button'
import { Input } from './ui/input'
import { OptionSelect, type SelectOption } from './ui/option-select'
import { PasswordInput } from './ui/password-input'
import { SettingsRow } from './ui/settings/settings-layout'
import { Spinner } from './ui/spinner'
import { PasteWireGuardButton } from './wireguard-paste'

export function EntryRouteFields({ draft, saved, busy, onChange, onPickWireguard, onPasteWireguard }: {
  draft: EntryDraft
  saved?: EntryRouteView
  busy: boolean
  onChange: Dispatch<SetStateAction<EntryDraft>>
  onPickWireguard: () => void
  onPasteWireguard?: (text: string) => Promise<void>
}) {
  const [servers, setServers] = useState<ServerView[] | null>(null)
  useEffect(() => {
    if (draft.kind !== 'sshServer') return
    let active = true
    void api.listServers().then(list => {
      if (!active) return
      setServers(list)
      const first = list[0]?.id
      if (first) onChange(prev => (prev.serverId ? prev : { ...prev, serverId: first }))
    }, () => {
      if (active) setServers([])
    })
    return () => { active = false }
  }, [draft.kind, onChange])

  const keepsPassword = Boolean(saved?.hasPassword && draft.user === (saved.user ?? ''))
  if (draft.kind === 'off') return null

  if (draft.kind === 'wireguard') {
    const current = saved?.kind === 'wireguard' && saved.endpoint
      ? t('{endpoint} · {address}', { endpoint: saved.endpoint, address: saved.address ?? '' })
      : t('No WireGuard configuration selected yet.')
    return (
      <SettingsRow title={t('WireGuard file')} icon={<FileKey2Icon />} description={current}
        control={
          <div className="flex items-center gap-1.5">
            {onPasteWireguard ? <PasteWireGuardButton disabled={busy} onApply={onPasteWireguard} /> : null}
            <Button size="xs" variant="outline" disabled={busy} onClick={onPickWireguard}>
              {busy ? <Spinner /> : null}
              {t('Choose .conf…')}
            </Button>
          </div>
        } />
    )
  }

  if (draft.kind === 'sshServer') {
    const loadingServers = servers === null
    const options: SelectOption<string>[] = (servers ?? []).map(s => ({ value: s.id, label: `${s.name} (${s.host})` }))
    const description = loadingServers
      ? t('Loading servers…')
      : options.length
        ? t('Opens a local SOCKS5 tunnel over ssh -N -D using this server.')
        : t('Add a server in Settings → Servers first.')
    return (
      <SettingsRow title={t('SSH server')} icon={<ServerIcon />}
        description={description}
        control={loadingServers ? <Spinner /> : options.length ? (
          <OptionSelect label={t('SSH server')} className="w-64" value={draft.serverId}
            options={options} onChange={serverId => onChange({ ...draft, serverId })} />
        ) : null} />
    )
  }

  if (draft.kind === 'tor') {
    const validPort = parseTorPort(draft.port) !== null
    return (
      <SettingsRow title={t('Local Tor SOCKS5 port')} icon={<ShieldIcon />}
        description={validPort
          ? t('Tor adds latency and some proxy providers block Tor exit nodes.')
          : t('Port must be between 1 and 65535.')}
        control={
          <Input font="mono" aria-label={t('Local Tor SOCKS5 port')} value={draft.port}
            placeholder={String(DEFAULT_TOR_PORT)} className="w-32"
            onChange={e => onChange({ ...draft, port: e.currentTarget.value })} />
        } />
    )
  }

  return (
    <>
      <SettingsRow title={t('Entry address')} icon={<GlobeIcon />}
        control={
          <Input font="mono" aria-label={t('Entry address')} value={draft.endpoint} placeholder="host:port"
            className="w-64" onChange={e => onChange({ ...draft, endpoint: e.currentTarget.value })} />
        } />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={
          <Input aria-label={t('User')} value={draft.user} placeholder={t('none')} className="w-64"
            onChange={e => onChange({ ...draft, user: e.currentTarget.value })} />
        } />
      <SettingsRow title={t('Password')} icon={<KeyRoundIcon />}
        description={keepsPassword && draft.password === '' ? t('Saved in the secret store') : undefined}
        control={
          <PasswordInput aria-label={t('Password')} value={draft.password}
            placeholder={keepsPassword ? '••••••••' : t('none')} className="w-64" autoComplete="off"
            showLabel={t('Show the password')} hideLabel={t('Hide the password')}
            onChange={e => onChange({ ...draft, password: e.currentTarget.value })} />
        } />
    </>
  )
}
