import { type Dispatch, type SetStateAction, useEffect, useRef, useState } from 'react'
import { FolderOpenIcon } from 'lucide-react'
import { api, errorMessage, type ExitView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { visibleText } from '~/shared/lib/hidden-chars'
import {
  applyProbedHostKey, changeJump, emptySshExitForm, isSshHostKeyVerified, keepsSavedSshKey,
  keepsSavedSshPassphrase, parseSshPort, savedJump, sshEndpointKey, trustProbedHostKey,
  updateSshHost, updateSshPort, updateSshPrivateKey, updateSshUser, withSshKeyFile, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { SshHostKeyStatus } from '~/shared/ssh-host-key-box'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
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

function SshJumpBody({
  jump, savedJumpExit, port, probing, picking, error, matchNote, onUpdate, onPick, onProbe,
}: {
  jump: SshExitFormState
  savedJumpExit?: ExitView
  port: number | null
  probing: boolean
  picking: boolean
  error: string
  matchNote: boolean
  onUpdate: (edit: (prev: SshExitFormState) => SshExitFormState) => void
  onPick: () => void
  onProbe: () => void
}) {
  const keepsPass = keepsSavedSshPassphrase(jump, savedJumpExit)
  return (
    <div className="flex flex-col gap-2 pt-2.5">
      <div className="flex flex-wrap gap-2 sm:flex-nowrap">
        <div className="min-w-0 flex-1">
          <Input size="compact" font="mono" aria-label={t('Host')} placeholder={t('Host')}
            value={jump.host} onChange={e => { const v = e.currentTarget.value; onUpdate(j => updateSshHost(j, v)) }} />
        </div>
        <div className="w-20 shrink-0">
          <Input size="compact" font="mono" inputMode="numeric" aria-label={t('Port')} placeholder="22"
            value={jump.port} onChange={e => { const v = e.currentTarget.value; onUpdate(j => updateSshPort(j, v)) }} />
        </div>
        <div className="w-full sm:w-32">
          <Input size="compact" font="mono" aria-label={t('User')} placeholder={t('User')}
            value={jump.user} onChange={e => { const v = e.currentTarget.value; onUpdate(j => updateSshUser(j, v)) }} />
        </div>
      </div>
      <SshKeyFields form={jump} saved={savedJumpExit} pickingFile={picking}
        onPickFile={onPick}
        onPrivateKey={key => onUpdate(j => updateSshPrivateKey(j, key))}
        onPassphrase={passphrase => onUpdate(j => ({ ...j, passphrase, clearPassphrase: false }))} />
      {keepsPass || jump.clearPassphrase ? (
        <div className="flex items-center justify-between gap-2">
          <span className="text-2xs text-muted-foreground">
            {jump.clearPassphrase ? t('Saved passphrase will be cleared on save.') : t('Saved passphrase kept')}
          </span>
          <Button size="xs" variant="ghost"
            onClick={() => onUpdate(j => ({ ...j, passphrase: '', clearPassphrase: !j.clearPassphrase }))}>
            {jump.clearPassphrase ? t('Keep') : t('Clear')}
          </Button>
        </div>
      ) : null}
      <div className="flex flex-col gap-1.5 border-t border-border/60 pt-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-muted-foreground">{t('Host key')}</span>
          <Button size="xs" variant="outline" disabled={!port || !jump.host.trim() || probing}
            onClick={onProbe}>
            {probing ? <Spinner size="xs" /> : null}
            {isSshHostKeyVerified(jump) ? t('Re-verify') : t('Verify host key')}
          </Button>
        </div>
        <SshHostKeyStatus form={jump} error={error} matchNote={matchNote}
          onTrust={() => onUpdate(trustProbedHostKey)} />
      </div>
    </div>
  )
}

export function SshJumpFields({ form, saved, profileId, serverId, busy, compact = false, onChange }: {
  form: SshExitFormState
  saved?: ExitView
  profileId?: string
  serverId?: string
  busy: boolean
  compact?: boolean
  onChange: Dispatch<SetStateAction<SshExitFormState>>
}) {
  const [error, setError] = useState('')
  const [matchNote, setMatchNote] = useState(false)
  const [probing, setProbing] = useState(false)
  const [picking, setPicking] = useState(false)
  const probeSeqRef = useRef(0)
  const jump = form.jump
  const savedJumpExit = savedJump(saved)
  const savedJumpHost = saved?.ssh?.jump?.host ?? ''
  const savedJumpPort = saved?.ssh?.jump?.port ?? 0
  const savedJumpUser = saved?.ssh?.jump?.user ?? ''
  const scopeKey = `${profileId ?? ''}|${serverId ?? ''}|${savedJumpHost}|${savedJumpPort}|${savedJumpUser}`
  const [prevScope, setPrevScope] = useState(scopeKey)
  const port = jump ? parseSshPort(jump.port) : null

  if (prevScope !== scopeKey) {
    setPrevScope(scopeKey)
    setError('')
    setMatchNote(false)
    setProbing(false)
  }

  useEffect(() => {
    probeSeqRef.current += 1
  }, [scopeKey])

  const update = (edit: (prev: SshExitFormState) => SshExitFormState) => {
    probeSeqRef.current += 1
    setError('')
    setMatchNote(false)
    onChange(curr => curr.jump ? changeJump(curr, edit(curr.jump)) : curr)
  }
  const probe = async () => {
    if (!jump || port === null || probing) return
    const seq = ++probeSeqRef.current
    const probedFor = sshEndpointKey(jump.host, port)
    const snapshot = jump
    setProbing(true)
    setError('')
    setMatchNote(false)
    try {
      const key = await api.probeSshExitHostKey(snapshot.host.trim(), port, { profileId, serverId })
      if (probeSeqRef.current !== seq) return
      const res = applyProbedHostKey(snapshot, key, probedFor)
      setMatchNote(res.alreadyMatched)
      onChange(curr => curr.jump ? changeJump(curr, applyProbedHostKey(curr.jump, key, probedFor).form) : curr)
    } catch (e) {
      if (probeSeqRef.current === seq) setError(errorMessage(e))
    } finally {
      if (probeSeqRef.current === seq) setProbing(false)
    }
  }
  const pick = async () => {
    if (picking) return
    setPicking(true)
    setError('')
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
    <fieldset
      className={cn(
        'flex min-w-0 flex-col',
        compact ? 'border-b border-border/60 pb-2.5' : 'px-3 py-3 sm:px-4',
      )}
      disabled={busy || probing || picking}
      aria-label={t('SSH jump host')}
    >
      <div className="flex items-center justify-between gap-2 text-xs font-medium text-foreground">
        <span>{t('SSH jump host')}</span>
        <Switch aria-label={t('SSH jump host')} checked={Boolean(jump)} disabled={busy || probing || picking}
          onCheckedChange={on => {
            probeSeqRef.current += 1
            setError('')
            setMatchNote(false)
            onChange(prev => changeJump(prev, on ? emptySshExitForm() : undefined))
          }} />
      </div>
      <Collapsible open={Boolean(jump)}>
        <CollapsiblePanel>
          {jump ? (
            <SshJumpBody
              jump={jump} savedJumpExit={savedJumpExit} port={port}
              probing={probing} picking={picking} error={error} matchNote={matchNote}
              onUpdate={update} onPick={() => { void pick() }} onProbe={() => { void probe() }}
            />
          ) : null}
        </CollapsiblePanel>
      </Collapsible>
    </fieldset>
  )
}

export function TargetHostKey({ value, onChange, disabled, compact = false }: {
  value: string
  onChange: (value: string) => void
  disabled: boolean
  compact?: boolean
}) {
  return (
    <label className={cn(
      'flex flex-col gap-2 text-xs text-muted-foreground',
      compact ? 'border-t border-border/60 pt-2' : 'px-3 py-3 sm:px-4',
    )}>
      {t('For a remote profile, paste the target server’s public host key and confirm its fingerprint.')}
      <Input size={compact ? 'compact' : 'default'} font="mono" placeholder="ssh-ed25519 …"
        value={value} disabled={disabled} onChange={e => onChange(e.currentTarget.value)} />
    </label>
  )
}
