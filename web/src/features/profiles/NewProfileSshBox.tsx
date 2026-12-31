/* Compact inline SSH Proxy exit configuration box for «New profile»
   (`NewProfileNetworkField.tsx`). Supports saved-server prefill (keys stay in
   Rust), manual key paste or file picker, optional passphrase, and explicit
   TOFU host-key confirmation before Create is enabled. */
import { type Dispatch, type SetStateAction, useState } from 'react'
import { SshJumpFields, SshKeyFields, TargetHostKey } from '~/shared/ssh-jump-fields'

import { api, errorMessage, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { SshHostKeyStatus } from '~/shared/ssh-host-key-box'
import {
  applyProbedHostKey, applyServerPrefill, changeTargetKey, jumpForProbe, isSshHostKeyVerified, parseSshPort, sshEndpointKey, trustProbedHostKey,
  updateSshHost, updateSshPort, updateSshPrivateKey, updateSshUser, withSshKeyFile, routedServerOf, type RoutedServer, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { Spinner } from '~/shared/ui/spinner'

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

function useNewProfileSshState({
  servers, form, onChange, onError, placedOn,
}: {
  servers: readonly ServerView[]
  placedOn?: string
  form: SshExitFormState
  onChange: Dispatch<SetStateAction<SshExitFormState>>
  onError: (msg: string) => void
}) {
  const targetKey = form.suppliedKey ?? ''
  const manual = Boolean(placedOn && form.jump)
  const [probing, setProbing] = useState(false)
  const [prefilling, setPrefilling] = useState(false)
  const [pickingFile, setPickingFile] = useState(false)
  const [matchNote, setMatchNote] = useState(false)
  const [routed, setRouted] = useState<RoutedServer | null>(null)
  const [prevPlacedOn, setPrevPlacedOn] = useState(placedOn)

  if (prevPlacedOn !== placedOn) {
    setPrevPlacedOn(placedOn)
    setRouted(null)
    setMatchNote(false)
  }

  const clearTargetStatus = () => { onError(''); setRouted(null); setMatchNote(false) }
  const onJumpChange: Dispatch<SetStateAction<SshExitFormState>> = next => {
    clearTargetStatus()
    onChange(next)
  }

  const pickServer = async (serverId: string) => {
    if (!serverId || prefilling) return
    setPrefilling(true)
    clearTargetStatus()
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
    const jump = jumpForProbe(form)
    if (!form.host.trim() || port === null || probing || jump === null) return
    if (manual && !targetKey.trim()) return
    const snapshot = form
    const probedFor = sshEndpointKey(snapshot.host, port)
    setProbing(true)
    clearTargetStatus()
    try {
      const probed = await api.probeSshExitHostKey(snapshot.host.trim(), port, { serverId: placedOn, ...(jump ? { jump } : {}), ...(manual ? { suppliedKey: targetKey.trim() } : {}) })
      const { alreadyMatched } = applyProbedHostKey(snapshot, probed, probedFor)
      setMatchNote(alreadyMatched)
      onChange(curr => (curr.jump !== snapshot.jump || curr.suppliedKey !== snapshot.suppliedKey
        ? curr
        : applyProbedHostKey(curr, probed, probedFor).form))
    } catch (e: unknown) {
      setRouted(routedServerOf(e))
      onError(errorMessage(e))
    } finally {
      setProbing(false)
    }
  }

  return {
    targetKey, manual, probing, prefilling, pickingFile, matchNote, setMatchNote, routed,
    clearTargetStatus, onJumpChange, pickServer, pickKeyFile, probeHostKey,
  }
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
  const st = useNewProfileSshState({ servers, form, onChange, onError, placedOn })
  const canProbe = jumpForProbe(form) !== null && Boolean(form.host.trim() && parseSshPort(form.port) !== null)
  const verified = isSshHostKeyVerified(form)

  return (
    <div className="flex flex-col gap-2.5 rounded-md border border-border/60 bg-background p-2.5">
      <SshJumpFields compact serverId={placedOn} form={form} onChange={st.onJumpChange} busy={st.probing || st.prefilling} />
      <ServerPrefillBar servers={form.jump ? [] : servers} prefilling={st.prefilling} selectedId={form.fromServerId ?? ''}
        onPick={id => { void st.pickServer(id) }} />
      <div className="flex flex-wrap gap-2 sm:flex-nowrap">
        <div className="min-w-0 flex-1">
          <Input size="compact" font="mono" aria-label={t('Host')} placeholder="203.0.113.10"
            value={form.host} disabled={st.probing}
            onChange={e => { const v = e.currentTarget.value; st.clearTargetStatus(); onChange(c => updateSshHost(c, v)) }} />
        </div>
        <div className="w-20 shrink-0">
          <Input size="compact" font="mono" inputMode="numeric" aria-label={t('Port')} placeholder="22"
            value={form.port} disabled={st.probing}
            onChange={e => { const v = e.currentTarget.value; st.clearTargetStatus(); onChange(c => updateSshPort(c, v)) }} />
        </div>
        <div className="w-full sm:w-36">
          <Input size="compact" font="mono" aria-label={t('User')} placeholder="ubuntu"
            value={form.user}
            onChange={e => { const user = e.currentTarget.value; onChange(c => updateSshUser(c, user)) }} />
        </div>
      </div>
      <SshKeyFields form={form} pickingFile={st.pickingFile}
        onPrivateKey={text => onChange(c => updateSshPrivateKey(c, text))}
        onPickFile={() => { void st.pickKeyFile() }}
        onPassphrase={passphrase => onChange(c => ({ ...c, passphrase }))} />
      {st.manual ? (
        <TargetHostKey compact value={st.targetKey} disabled={st.probing}
          onChange={value => { st.clearTargetStatus(); onChange(c => changeTargetKey(c, value)) }} />
      ) : null}
      <div className="flex flex-col gap-1.5 border-t border-border/60 pt-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-muted-foreground">{t('Host key')}</span>
          <Button size="xs" variant="outline" disabled={st.probing || !canProbe || (st.manual && !st.targetKey.trim())}
            onClick={() => { void st.probeHostKey() }}>
            {st.probing ? <Spinner size="xs" /> : null}
            {verified ? t('Re-verify') : t('Verify host key')}
          </Button>
        </div>
        <SshHostKeyStatus form={form} error={error} matchNote={st.matchNote}
          routed={st.routed} onUseServer={id => { void st.pickServer(id) }}
          onTrust={() => { st.setMatchNote(false); onChange(trustProbedHostKey) }} />
      </div>
    </div>
  )
}
