/* «New profile» on a server without virtualization (Direct VPS, ADR 0032):
   the opt-in on a server that has both modes, the one-profile limit, one
   plain line on what the mode is (the full list under «More»), and, next to
   the server choice, a warning when the server logs in as root (the profile
   then runs as root there; allowed, a separate user is safer) with
   «Create anclav user» right there. */
import { useState, type ReactNode } from 'react'
import { ServerIcon, TriangleAlertIcon, UserPlusIcon } from 'lucide-react'

import { api, errorMessage, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { runsAsRoot } from './new-profile-model'

export function DirectHostModeSection({
  selectedServer,
  canOptInDirect,
  isDirectHost,
  directLimitReached,
  directHostOptIn,
  serverError,
  onDirectHostOptIn,
  onServerChanged,
}: {
  selectedServer: ServerView | undefined
  canOptInDirect: boolean
  isDirectHost: boolean
  directLimitReached: boolean
  directHostOptIn: boolean
  /** Why the core refused the server picked for this profile. */
  serverError: string
  onDirectHostOptIn: (next: boolean) => void
  onServerChanged: (server: ServerView) => void
}) {
  return (
    <>
      {canOptInDirect ? (
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Direct VPS mode (Advanced)')}</span>
            <span className="text-xs text-muted-foreground">
              {t('Run 1 profile directly on this server without a KVM microVM.')}
            </span>
          </div>
          <Switch
            aria-label={t('Direct VPS mode (Advanced)')}
            checked={directHostOptIn}
            onCheckedChange={v => onDirectHostOptIn(Boolean(v))}
          />
        </div>
      ) : null}
      {directLimitReached && selectedServer ? (
        <Notice tone="warning">
          <VisibleText
            text={t('«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).', {
              name: selectedServer.name,
              existing: selectedServer.profiles[0] ?? '',
            })}
          />
        </Notice>
      ) : runsAsRoot(selectedServer, isDirectHost) && selectedServer ? (
        <RootNotice server={selectedServer} onServerChanged={onServerChanged} />
      ) : serverError ? (
        <Notice tone="warning"><VisibleText text={serverError} /></Notice>
      ) : isDirectHost ? (
        <DirectHostAbout />
      ) : null}
    </>
  )
}

function Notice({ tone, children }: { tone: 'warning' | 'info'; children: ReactNode }) {
  return (
    <div role={tone === 'warning' ? 'alert' : 'status'}
      className="flex items-start gap-2 rounded-2xl stage-panel px-3.5 py-2.5 text-xs text-foreground">
      {tone === 'warning'
        ? <TriangleAlertIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-warning" />
        : <ServerIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />}
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">{children}</div>
    </div>
  )
}

/** The server logs in as root: the profile will run as root (allowed); a
 *  separate user is safer, and can be made right here. */
function RootNotice({ server, onServerChanged }: {
  server: ServerView
  onServerChanged: (server: ServerView) => void
}) {
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState('')
  const create = () => {
    setBusy(true)
    setFailure('')
    api.setupServerUser(server.id).then(onServerChanged, (e: unknown) => setFailure(errorMessage(e)))
      .finally(() => setBusy(false))
  }
  return (
    <Notice tone="warning">
      <span>
        <VisibleText text={t('«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.', { name: server.name })} />
      </span>
      <span className="flex flex-wrap items-center gap-2">
        <Button size="xs" variant="outline" disabled={busy} onClick={create}>
          {busy ? <Spinner /> : <UserPlusIcon aria-hidden />}
          {t('Create anclav user')}
        </Button>
      </span>
      {failure ? <span className="text-destructive-foreground"><VisibleText text={failure} /></span> : null}
    </Notice>
  )
}

/** One plain line on the mode; what it has and lacks under «More». */
function DirectHostAbout() {
  const [open, setOpen] = useState(false)
  return (
    <Notice tone="info">
      <span className="text-muted-foreground">
        {t('This profile runs directly on the server, without its own virtual machine: one profile per server.')}
        {' '}
        <InlineButton tone="muted" className="align-baseline font-normal underline decoration-dotted underline-offset-2"
          aria-expanded={open} onClick={() => setOpen(v => !v)}>
          {open ? t('Less') : t('More')}
        </InlineButton>
      </span>
      {open ? (
        <span className="text-muted-foreground">
          {t('Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.')}
        </span>
      ) : null}
    </Notice>
  )
}
