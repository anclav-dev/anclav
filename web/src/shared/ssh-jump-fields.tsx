import { type Dispatch, type SetStateAction, useState } from 'react'
import { FolderOpenIcon } from 'lucide-react'
import { api, errorMessage, type ExitView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { visibleText } from '~/shared/lib/hidden-chars'
import {
  applyProbedHostKey, changeJump, emptySshExitForm, isSshHostKeyVerified, keepsSavedSshKey,
  keepsSavedSshPassphrase, parseSshPort, savedJump, sshEndpointKey, trustProbedHostKey,
  updateSshHost, updateSshPort, updateSshPrivateKey, updateSshUser, withSshKeyFile, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { SshHostKeyStatus } from '~/shared/ssh-host-key-box'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { PasswordInput } from '~/shared/ui/password-input'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

export function SshKeyFields({
  form, saved, pickingFile, onPrivateKey, onPickFile, onPassphrase,
}: {
  form: SshExitFormState
  saved?: ExitView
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
                : keepsSavedSshKey(form, saved) ? t('Saved key kept (paste to replace)')
                : '-----BEGIN OPENSSH PRIVATE KEY-----'
          }
          value={form.privateKey}
          onChange={e => onPrivateKey(e.currentTarget.value)}
        />
      </div>
      <PasswordInput
        size="compact"
        aria-label={t('Passphrase (optional)')}
        placeholder={keepsSavedSshPassphrase(form, saved) ? t('Saved passphrase kept') : t('Passphrase (optional)')}
        autoComplete="off"
        showLabel={t('Show the passphrase')}
        hideLabel={t('Hide the passphrase')}
        value={form.passphrase}
        onChange={e => onPassphrase(e.currentTarget.value)}
      />
    </>
  )
}

export function SshJumpFields({ form, saved, profileId, serverId, busy, onChange }: {
  form: SshExitFormState
  saved?: ExitView
  profileId?: string
  serverId?: string
  busy: boolean
  onChange: Dispatch<SetStateAction<SshExitFormState>>
}) {
  const [error, setError] = useState('')
  const [probing, setProbing] = useState(false)
  const [picking, setPicking] = useState(false)
  const jump = form.jump
  const port = jump && parseSshPort(jump.port)
  const update = (edit: (prev: SshExitFormState) => SshExitFormState) => {
    setError('')
    onChange(curr => curr.jump ? changeJump(curr, edit(curr.jump)) : curr)
  }
  const probe = async () => {
    if (!jump || !port || probing) return
    setProbing(true)
    try {
      const key = await api.probeSshExitHostKey(jump.host.trim(), port, { profileId, serverId })
      update(prev => applyProbedHostKey(prev, key, sshEndpointKey(jump.host, port)).form)
    } catch (e) {
      setError(errorMessage(e))
    } finally {
      setProbing(false)
    }
  }
  const pick = async () => {
    setPicking(true)
    try {
      const file = await api.pickSshExitKeyFile()
      if (file) update(prev => withSshKeyFile(prev, file))
    } catch (e) {
      setError(errorMessage(e))
    } finally {
      setPicking(false)
    }
  }
  if (form.fromServerId) return null
  return (
    <fieldset className="flex min-w-0 flex-col gap-2 px-3 py-2" disabled={busy || probing || picking}
      aria-label={t('SSH jump host')}>
      <div className="flex items-center justify-between gap-2 text-xs font-medium">
        <span>{t('SSH jump host')}</span>
        <Switch aria-label={t('SSH jump host')} checked={Boolean(jump)} disabled={busy || probing || picking}
          onCheckedChange={on => {
            setError('')
            onChange(prev => changeJump(prev, on ? emptySshExitForm() : undefined))
          }} />
      </div>
      {jump ? (
        <>
          <div className="flex flex-wrap gap-2">
            <Input className="min-w-0 flex-1" size="compact" aria-label={t('Host')} placeholder={t('Host')}
              value={jump.host} onChange={e => { const v = e.currentTarget.value; update(j => updateSshHost(j, v)) }} />
            <Input className="w-20" size="compact" inputMode="numeric" aria-label={t('Port')} placeholder="22"
              value={jump.port} onChange={e => { const v = e.currentTarget.value; update(j => updateSshPort(j, v)) }} />
            <Input className="w-32" size="compact" aria-label={t('User')} placeholder={t('User')}
              value={jump.user} onChange={e => { const v = e.currentTarget.value; update(j => updateSshUser(j, v)) }} />
          </div>
          <SshKeyFields form={jump} saved={savedJump(saved)} pickingFile={picking}
            onPickFile={() => { void pick() }}
            onPrivateKey={key => update(j => updateSshPrivateKey(j, key))}
            onPassphrase={passphrase => update(j => ({ ...j, passphrase, clearPassphrase: false }))} />
          {keepsSavedSshPassphrase(jump, savedJump(saved)) || jump.clearPassphrase ? (
            <Button size="xs" variant="ghost"
              onClick={() => update(j => ({ ...j, clearPassphrase: !j.clearPassphrase }))}>
              {jump.clearPassphrase ? t('Keep') : t('Clear')}
            </Button>
          ) : null}
          <Button size="xs" variant="outline" disabled={!port || !jump.host.trim() || probing}
            onClick={() => { void probe() }}>
            {probing ? <Spinner size="xs" /> : null}
            {isSshHostKeyVerified(jump) ? t('Re-verify') : t('Verify host key')}
          </Button>
          <SshHostKeyStatus form={jump} error={error} matchNote={false} onTrust={() => update(trustProbedHostKey)} />
        </>
      ) : null}
    </fieldset>
  )
}

export function TargetHostKey({ value, onChange, disabled }: {
  value: string
  onChange: (value: string) => void
  disabled: boolean
}) {
  return (
    <label className="flex flex-col gap-2 px-3 py-2 text-xs text-muted-foreground">
      {t('For a remote profile, paste the target server’s public host key and confirm its fingerprint.')}
      <Input font="mono" placeholder="ssh-ed25519 …" value={value} disabled={disabled}
        onChange={e => onChange(e.currentTarget.value)} />
    </label>
  )
}
