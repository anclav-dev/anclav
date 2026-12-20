/* Compact inline SSH Proxy exit configuration box for «New profile»
   (`NewProfileNetworkField.tsx`). Supports saved-server prefill (keys stay in
   Rust), manual key paste or file picker, optional passphrase, and explicit
   TOFU host-key confirmation before Create is enabled. */
import { type Dispatch, type SetStateAction, useState } from 'react'
import { FolderOpenIcon } from 'lucide-react'

import { api, errorMessage, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { visibleText } from '~/shared/lib/hidden-chars'
import { SshHostKeyStatus } from '~/shared/ssh-host-key-box'
import {
  applyProbedHostKey, applyServerPrefill, isSshHostKeyVerified, parseSshPort, sshEndpointKey, trustProbedHostKey,
  updateSshHost, updateSshPort, updateSshPrivateKey, updateSshUser, withSshKeyFile, routedServerOf, type RoutedServer, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

function ServerPrefillBar({
  servers, prefilling, selectedId, onPick,
}: {
  servers: readonly ServerView[]
  prefilling: boolean
  selectedId: string
  onPick: (serverId: string) => void
}) {
  if (servers.length === 0) return null
  const options: SelectOption<string>[] = [
    { value: '', label: t('Fill from saved server…'), disabled: true },
    ...servers.map(s => ({
      value: s.id,
      label: s.name,
      detail: `${s.user}@${s.host}:${s.port}`,
    })),
  ]
  return (
    <div className="flex items-center gap-2">
      <div className="min-w-0 flex-1">
        <OptionSelect
          label={t('Fill from saved server')}
          value={selectedId}
          options={options}
          disabled={prefilling}
          onChange={onPick}
        />
      </div>
      {prefilling ? <Spinner size="xs" /> : null}
    </div>
  )
}

function SshKeyFields({
  form, pickingFile, onPrivateKey, onPickFile, onPassphrase,
}: {
  form: SshExitFormState
  pickingFile: boolean
  onPrivateKey: (text: string) => void
  onPickFile: () => void
  onPassphrase: (text: string) => void
}) {
  return (
    <>
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-muted-foreground">{t('Private key')}</span>
          <Button size="xs" variant="outline" disabled={pickingFile} onClick={onPickFile}>
            {pickingFile ? <Spinner size="xs" /> : <FolderOpenIcon aria-hidden />}
            {t('Load from file')}
          </Button>
        </div>
        {form.fromServerId && form.fromServerName ? (
          <Badge variant="quiet" className="max-w-full self-start">
            <span className="truncate">
              <VisibleText
                text={t('A new key for tunnels only will be allowed on {server}', {
                  server: form.fromServerName,
                })}
              />
            </span>
          </Badge>
        ) : null}
        <Textarea
          size="sm"
          rows={2}
          className="font-mono text-xs"
          aria-label={t('Private key')}
          placeholder={
            form.fromServerId
              ? t('A key for tunnels only is made on save (paste to replace)')
              : form.pickedKey
                ? t('Key loaded from {file} (paste to replace)', { file: visibleText(form.pickedKey.label) })
                : '-----BEGIN OPENSSH PRIVATE KEY-----'
          }
          value={form.privateKey}
          onChange={e => onPrivateKey(e.currentTarget.value)}
        />
      </div>
      <PasswordInput
        size="compact"
        aria-label={t('Passphrase (optional)')}
        placeholder={t('Passphrase (optional)')}
        autoComplete="off"
        showLabel={t('Show the passphrase')}
        hideLabel={t('Hide the passphrase')}
        value={form.passphrase}
        onChange={e => onPassphrase(e.currentTarget.value)}
      />
    </>
  )
}

export function NewProfileSshBox({
  servers, form, error, onChange, onError, placedOn,
}: {
  servers: readonly ServerView[]
  /** The server the new profile goes on, if any: its exit's host key is probed from there. */
  placedOn?: string
  form: SshExitFormState
  error: string
  /** Functional updates: answers that arrive later never overwrite newer edits. */
  onChange: Dispatch<SetStateAction<SshExitFormState>>
  onError: (msg: string) => void
}) {
  const [probing, setProbing] = useState(false)
  const [prefilling, setPrefilling] = useState(false)
  const [pickingFile, setPickingFile] = useState(false)
  const [matchNote, setMatchNote] = useState(false)
  const [routed, setRouted] = useState<RoutedServer | null>(null)

  const canProbe = Boolean(form.host.trim() && parseSshPort(form.port) !== null)
  const verified = isSshHostKeyVerified(form)

  const pickServer = async (serverId: string) => {
    if (!serverId || prefilling) return
    setPrefilling(true)
    onError(''); setRouted(null); setMatchNote(false)
    try {
      const prefill = await api.serverSshExitPrefill(serverId)
      const serverName = servers.find(s => s.id === serverId)?.name ?? prefill.host
      onChange(curr => applyServerPrefill(curr, prefill, serverName))
    } catch (e: unknown) {
      onError(errorMessage(e))
    } finally {
      setPrefilling(false)
    }
  }

  const pickKeyFile = async () => {
    if (pickingFile) return
    setPickingFile(true)
    onError('')
    try {
      const picked = await api.pickSshExitKeyFile()
      if (picked !== null) onChange(curr => withSshKeyFile(curr, picked))
    } catch (e: unknown) {
      onError(errorMessage(e))
    } finally {
      setPickingFile(false)
    }
  }

  const probeHostKey = async () => {
    const port = parseSshPort(form.port)
    if (!form.host.trim() || port === null || probing) return
    const probedFor = sshEndpointKey(form.host, port)
    setProbing(true)
    onError(''); setRouted(null); setMatchNote(false)
    try {
      const probed = await api.probeSshExitHostKey(form.host.trim(), port, { serverId: placedOn })
      onChange(curr => {
        const res = applyProbedHostKey(curr, probed, probedFor)
        if (res.alreadyMatched) setMatchNote(true)
        return res.form
      })
    } catch (e: unknown) {
      setRouted(routedServerOf(e))
      onError(errorMessage(e))
    } finally {
      setProbing(false)
    }
  }

  return (
    <div className="flex flex-col gap-2.5 rounded-md border border-border/60 bg-background p-2.5">
      <ServerPrefillBar servers={servers} prefilling={prefilling} selectedId={form.fromServerId ?? ''}
        onPick={id => { void pickServer(id) }} />
      <div className="flex flex-wrap gap-2 sm:flex-nowrap">
        <div className="min-w-0 flex-1">
          <Input size="compact" font="mono" aria-label={t('Host')} placeholder="203.0.113.10"
            value={form.host} disabled={probing}
            onChange={e => { const v = e.currentTarget.value; onError(''); setRouted(null); setMatchNote(false); onChange(c => updateSshHost(c, v)) }} />
        </div>
        <div className="w-20 shrink-0">
          <Input size="compact" font="mono" inputMode="numeric" aria-label={t('Port')} placeholder="22"
            value={form.port} disabled={probing}
            onChange={e => { const v = e.currentTarget.value; onError(''); setRouted(null); setMatchNote(false); onChange(c => updateSshPort(c, v)) }} />
        </div>
        <div className="w-full sm:w-36">
          <Input size="compact" font="mono" aria-label={t('User')} placeholder="ubuntu"
            value={form.user}
            onChange={e => { const user = e.currentTarget.value; onChange(c => updateSshUser(c, user)) }} />
        </div>
      </div>
      <SshKeyFields form={form} pickingFile={pickingFile}
        onPrivateKey={text => onChange(c => updateSshPrivateKey(c, text))}
        onPickFile={() => { void pickKeyFile() }}
        onPassphrase={passphrase => onChange(c => ({ ...c, passphrase }))} />
      <div className="flex flex-col gap-1.5 border-t border-border/60 pt-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-muted-foreground">{t('Host key')}</span>
          <Button size="xs" variant="outline" disabled={probing || !canProbe}
            onClick={() => { void probeHostKey() }}>
            {probing ? <Spinner size="xs" /> : null}
            {verified ? t('Re-verify') : t('Verify host key')}
          </Button>
        </div>
        <SshHostKeyStatus form={form} error={error} matchNote={matchNote}
          routed={routed} onUseServer={id => { void pickServer(id) }}
          onTrust={() => { setMatchNote(false); onChange(trustProbedHostKey) }} />
      </div>
    </div>
  )
}
