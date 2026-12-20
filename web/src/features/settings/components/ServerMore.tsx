/* A server's «More»: what is rarely needed, closed by default — the facts
   its check found, what keeps machines from running and how to fix it, the
   app's part there, the login (with the app's public key to copy) and the
   server's identity (its host key to copy and compare). Plain words first;
   technical names only here, each with what it means. */
import { useState } from 'react'
import {
  ChevronDownIcon, CpuIcon, FingerprintIcon, KeyRoundIcon, SlidersHorizontalIcon, TriangleAlertIcon, UserPlusIcon,
} from 'lucide-react'

import { api, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { desktopPlatform } from '~/shared/lib/platform'
import { storeName } from '~/shared/secret-store-words'
import { Button } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { CopyButton } from '~/shared/ui/copy-button'
import { showError } from '~/shared/ui/error-toast'
import { Hint } from '~/shared/ui/hint'
import { ListRowButton } from '~/shared/ui/list-row'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { GIB, sizeText } from '~/shared/format'

import { HostKeyCompare, HostKeyFact } from './ServerHostKey'
import { ServerPartRow } from './ServerPartRow'
import type { ServerInstall } from './use-server-install'
import { serverProblemInfo } from './server-problems'
import { pinnedHostKey } from './server-key'
import { serverMode } from './server-status'

export function ServerMore({ server, hasProfiles, install, onChange }: {
  server: ServerView
  hasProfiles: boolean
  install: ServerInstall
  onChange: (s: ServerView) => void
}) {
  const [open, setOpen] = useState(false)
  const pin = pinnedHostKey(server)
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="overflow-clip">
      <ListRowButton flush aria-expanded={open}
        leading={<SlidersHorizontalIcon aria-hidden className="size-4 text-muted-foreground" />}
        label={t('More')}
        description={t('System, fixes, the app’s part, login keys and the server’s identity')}
        trailing={<ChevronDownIcon aria-hidden className={cn(
          'size-4 text-muted-foreground transition-transform duration-hover ease-out motion-reduce:transition-none',
          open && 'rotate-180',
        )} />}
        onClick={() => setOpen(v => !v)} />
      <CollapsiblePanel>
        <SettingsGroup variant="fold">
          <ServerFactsRow server={server} />
          <ServerProblemsRows server={server} />
          {server.health.state === 'checked' ? <ServerPartRow server={server} install={install} onChange={onChange} /> : null}
          {server.isRoot ? <RootUserRow server={server} hasProfiles={hasProfiles} onChange={onChange} /> : null}
          <SettingsRow title={t('Login')} icon={<KeyRoundIcon />}
            description={server.ownKey
              ? <VisibleText text={t('Key «{name}» from {sshDir}', { name: server.ownKey, sshDir: desktopPlatform() === 'windows' ? '%USERPROFILE%\\.ssh' : '~/.ssh' })} />
              : t('A key kept in {store}; the app adds it to the server itself. Its public half:', { store: storeName('keychain') })}
            control={(
              <Hint text={t('The account and address the app logs in with')}>
                <span className="font-mono text-xs text-muted-foreground"><VisibleText text={`${server.user}@${server.host}:${server.port}`} /></span>
              </Hint>
            )}>
            {server.publicKey ? (
              <CommandBlock command={server.publicKey}
                action={<CopyButton text={server.publicKey} label={t('Copy the public key')} />} />
            ) : null}
          </SettingsRow>
          {pin ? (
            <SettingsRow title={t('Server’s identity')} icon={<FingerprintIcon />}
              description={t('Its host key, pinned at the first connection: the app talks only to the server that has it.')}>
              <div className="flex flex-col gap-1.5">
                <HostKeyFact pin={pin} />
                <HostKeyCompare pin={pin} />
              </div>
            </SettingsRow>
          ) : null}
        </SettingsGroup>
      </CollapsiblePanel>
    </Collapsible>
  )
}

/** What the check found, and ssh's own words when the app has none. */
function ServerFactsRow({ server }: { server: ServerView }) {
  const h = server.health
  if (h.state === 'unreachable' && h.reason) {
    return (
      <SettingsRow title={t('What the server said')} icon={<CpuIcon />}
        description={<span className="break-all font-mono"><VisibleText text={h.reason} /></span>} />
    )
  }
  if (h.state !== 'checked' || !h.facts) return null
  const f = h.facts
  const facts = [
    `${f.os} · ${f.machine}`,
    t('kernel {v}', { v: f.kernel }),
    ...(f.freeGib === null ? [] : [t('{size} free', { size: sizeText(f.freeGib * GIB) })]),
    ...(f.gocryptfs ? ['gocryptfs'] : []),
  ].join(' · ')
  const mode = serverMode(server)
  return (
    <SettingsRow title={t('System')} icon={<CpuIcon />}
      description={(
        <span className="flex flex-col gap-0.5">
          <VisibleText text={facts} />
          {mode === 'vm' && !f.supportsCpuIdentity
            ? <span>{t('Custom CPU identity unavailable (requires arm64 Linux 6.15+).')}</span>
            : null}
        </span>
      )} />
  )
}

function ServerProblemsRows({ server }: { server: ServerView }) {
  const mode = serverMode(server)
  const seen = new Set([...server.health.problems, ...(server.directProblems ?? [])])
  return (
    <>
      {[...seen].map(p => {
        const info = serverProblemInfo(p, server.user, mode)
        return (
          <SettingsRow key={p} title={info.title} description={info.fix}
            icon={<TriangleAlertIcon className={info.note ? undefined : 'text-warning'} />}>
            {info.command ? (
              <CommandBlock command={info.command}
                action={<CopyButton text={info.command} label={t('Copy the command')} />} />
            ) : null}
          </SettingsRow>
        )
      })}
    </>
  )
}

function RootUserRow({ server, hasProfiles, onChange }: { server: ServerView; hasProfiles: boolean; onChange: (s: ServerView) => void }) {
  const [busy, setBusy] = useState(false)
  const setup = () => {
    setBusy(true)
    api.setupServerUser(server.id).then(onChange, showError).finally(() => setBusy(false))
  }
  return (
    <SettingsRow title={t('Connected as root')} icon={<UserPlusIcon />}
      description={t('Machines can run as root, or you can create a dedicated non-root anclav user without sudo.')}
      status={hasProfiles ? <span>{t('Delete the profiles on this server before changing its address or login.')}</span> : undefined}
      control={
        <Hint wrap text={hasProfiles ? '' : t('Machines then run under their own account, not root')}>
          <Button size="xs" variant="outline" disabled={busy || hasProfiles} onClick={setup}>
            {busy ? <Spinner /> : <UserPlusIcon />}
            {t('Create anclav user')}
          </Button>
        </Hint>
      } />
  )
}
