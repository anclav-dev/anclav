/* The person's own blocked hosts (ADR 0007), refused at the exit besides the
   tools' no-telemetry presets (those are in «Providers»), with a field to add
   one. Every change is saved at once; a running machine takes it at its next
   start (the header says when one waits). A refusal stays under the row it is
   about. */
import { useState } from 'react'
import { BanIcon, GlobeLockIcon, PlusIcon, XIcon } from 'lucide-react'

import { api, type PresetChange, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { FailureNote } from '~/shared/ui/failure-note'

export function BlockedHostsSection({ profile, onChange }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
}) {
  const { blocked } = profile.privacy
  const [host, setHost] = useState('')
  const [busy, setBusy] = useState<string | null>(null)
  // The last refusal and the row it is about (a host, `add`).
  const [failure, setFailure] = useState<{ row: string; error: unknown } | null>(null)
  const failed = (row: string) => failure?.row === row ? <FailureNote error={failure.error} /> : undefined

  const run = (what: string, change: PresetChange, after?: () => void) => {
    setBusy(what)
    setFailure(null)
    api.changePresets(profile.id, [change])
      .then(p => {
        onChange(p)
        after?.()
      }, (error: unknown) => setFailure({ row: what, error }))
      .finally(() => setBusy(null))
  }
  const add = () => {
    if (host.trim()) run('add', { kind: 'block', host: host.trim() }, () => setHost(''))
  }

  return (
    <SettingsSection title={t('Blocked hosts')} icon={<BanIcon aria-hidden />}>
      {blocked.map(({ name, shown }) => (
        <SettingsRow key={name} title={<span className="font-mono text-xs">{shown}</span>} icon={<GlobeLockIcon />} status={failed(name)}
          control={
            <IconButton label={t('Unblock {host}', { host: shown })} disabled={busy === name}
              onClick={() => run(name, { kind: 'unblock', host: name })}>
              <XIcon aria-hidden />
            </IconButton>
          } />
      ))}
      <SettingsRow title={t('Add a host')} icon={<PlusIcon />} status={failed('add')}
        description={t('Refused at the exit, with every name under it.')}
        control={
          <div className="flex items-center gap-2">
            <Input font="mono" spellCheck={false} aria-label={t('Host to block')} value={host} placeholder="telemetry.example.com"
              className="w-64" aria-invalid={failure?.row === 'add' ? true : undefined}
              onChange={e => setHost(e.currentTarget.value)}
              onKeyDown={e => { if (e.key === 'Enter') add() }} />
            <Button size="xs" variant="outline" disabled={busy === 'add' || !host.trim()} onClick={add}>
              {busy === 'add' ? <Spinner /> : null}
              {t('Block')}
            </Button>
          </div>
        } />
    </SettingsSection>
  )
}

