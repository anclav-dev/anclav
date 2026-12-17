/* Explicit TOFU host-key verification status & confirmation box for native SSH
   proxy exits (ADR 0034). Shared by `SshExitRows` and `NewProfileSshBox`. */
import { ShieldAlertIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { isSshHostKeyVerified, type RoutedServer, type SshExitFormState } from '~/shared/ssh-exit-form'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { VisibleText } from '~/shared/ui/visible-text'

export function SshHostKeyStatus({
  form,
  error,
  matchNote,
  disabled,
  onTrust,
  routed,
  onUseServer,
}: {
  form: SshExitFormState
  error: string
  matchNote: boolean
  disabled?: boolean
  onTrust: () => void
  /** The refusal named one of the person's servers: «Use» fills from it. */
  routed?: RoutedServer | null
  onUseServer?: (id: string) => void
}) {
  const verified = isSshHostKeyVerified(form)

  if (error) {
    return (
      <p className="flex flex-wrap items-center gap-x-2 text-xs text-destructive-foreground">
        <VisibleText text={error} />
        {routed && onUseServer ? (
          <InlineButton disabled={disabled} onClick={() => onUseServer(routed.id)}>
            <VisibleText text={t('Use «{name}»', { name: routed.name })} />
          </InlineButton>
        ) : null}
      </p>
    )
  }

  if (form.probed) {
    const changed = Boolean(form.hostKey && form.probed.hostKey !== form.hostKey)
    return (
      <div className="flex flex-col gap-2 rounded-md border border-border/60 bg-field p-2.5">
        <div className="flex items-start gap-2">
          {changed ? <ShieldAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-warning" /> : null}
          <span className={changed ? 'text-xs text-warning-foreground' : 'text-xs text-foreground'}>
            {changed
              ? t('Host key changed — confirm the new fingerprint before saving.')
              : t('Confirm this SSH host key fingerprint before saving.')}
          </span>
        </div>
        <div className="flex flex-col gap-0.5 rounded-sm border border-border/60 bg-card px-2 py-1.5 font-mono">
          <span className="text-2xs text-muted-foreground">
            <VisibleText text={form.probed.keyType} />
          </span>
          <span className="break-all text-xs text-foreground">
            <VisibleText text={form.probed.fingerprint} />
          </span>
        </div>
        <div className="flex items-center justify-end">
          <Button size="xs" variant="outline" disabled={disabled} onClick={onTrust}>
            {t('Trust this host key')}
          </Button>
        </div>
      </div>
    )
  }

  if (verified) {
    return (
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
        <span className="inline-flex items-center gap-1.5 text-success-foreground">
          <Dot tone="ok" />
          <span>{matchNote ? t('Host key matches pinned key') : t('Host key verified')}</span>
        </span>
        <span className="break-all font-mono text-2xs text-muted-foreground">
          <VisibleText text={form.fingerprint} />
        </span>
      </div>
    )
  }

  return (
    <p className="text-2xs text-muted-foreground">
      {t('Verify the server’s host key fingerprint before saving.')}
    </p>
  )
}
