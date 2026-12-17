/* The server's identity (its SSH host key, pinned at the first connection):
   what the person compares with their hosting provider's console before the
   app sends the server a password or their key (`HostKeyCheck`), and the same
   key under the server's «More» with a copy button (`HostKeyFact`). */
import { Button } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { CopyButton } from '~/shared/ui/copy-button'
import { Dot } from '~/shared/ui/dot'
import { Hint } from '~/shared/ui/hint'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { t } from '~/shared/i18n'

import { hostKeyFile } from './server-key'

type Pin = { kind: string; fingerprint: string }

/** The key's fingerprint as OpenSSH prints it, with its kind above. */
export function HostKeyFact({ pin }: { pin: Pin }) {
  return (
    <div className="flex min-w-0 items-center gap-2 rounded-md border border-border/60 bg-card py-1 ps-2 pe-1 font-mono">
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="text-2xs text-muted-foreground"><VisibleText text={pin.kind} /></span>
        <span className="break-all text-xs text-foreground"><VisibleText text={pin.fingerprint} /></span>
      </span>
      <CopyButton text={pin.fingerprint} label={t('Copy the fingerprint')} />
    </div>
  )
}

/** How to read the same key on the server, to compare. */
export function HostKeyCompare({ pin }: { pin: Pin }) {
  const command = `ssh-keygen -lf ${hostKeyFile(pin.kind)}`
  return (
    <>
      <span className="text-xs text-muted-foreground">
        {t('Compare it with your hosting provider’s console, or run on the server:')}
      </span>
      <CommandBlock command={command} action={<CopyButton text={command} label={t('Copy the command')} />} />
    </>
  )
}

export function HostKeyCheck({ pin, confirmed, busy, disabled, onConfirm }: {
  pin: Pin | null
  confirmed: boolean
  busy: boolean
  disabled: boolean
  onConfirm: () => void
}) {
  if (!pin) {
    return (
      <p className="text-xs text-muted-foreground">
        {t('The app has not reached this server yet: check it first.')}
      </p>
    )
  }
  return (
    <div className="flex flex-col gap-2 rounded-md border border-border/60 bg-field p-2.5">
      <span className="text-xs font-medium text-foreground">{t('Is this your server?')}</span>
      <HostKeyFact pin={pin} />
      <HostKeyCompare pin={pin} />
      <div className="flex min-h-6 items-center justify-end">
        {confirmed ? (
          <Hint text={t('The app talks only to a server with this key')}>
            <span className="inline-flex items-center gap-1.5 text-xs text-success-foreground">
              <Dot tone="ok" />
              {t('Confirmed: this is your server')}
            </span>
          </Hint>
        ) : (
          <Hint text={t('Only if it matches what your hosting provider shows')}>
            <Button size="xs" variant="outline" disabled={disabled} onClick={onConfirm}>
              {busy ? <Spinner /> : null}
              {t('This is my server')}
            </Button>
          </Hint>
        )}
      </div>
    </div>
  )
}
