/* A server with swap on (ADR 0019): the machines' memory, keys included, may
   be written to its disk. «Turn swap off» does it there after a short
   confirmation — now and after restarts, as root or with sudo — and the
   server is checked again, so the row goes once it is off. A login without
   administrator rights changes nothing: the row then says so and shows the
   command to run by hand under «More» (always there for those who prefer). */
import { useState } from 'react'
import { PowerOffIcon, TriangleAlertIcon } from 'lucide-react'

import { api, CoreError, type ServerView, type SwapOffView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { CopyButton } from '~/shared/ui/copy-button'
import { FailureNote } from '~/shared/ui/failure-note'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

/** The same by hand: swap off now, a dated copy of fstab, then its swap lines
 *  commented out with the app's own rule (the third field is «swap»). */
export const SWAP_OFF_COMMAND =
  "sudo swapoff -a && sudo cp -p /etc/fstab /etc/fstab.before-swap-off-$(date +%Y%m%d%H%M%S) && "
  + "sudo awk '{ if ($1 !~ /^#/ && $3 == \"swap\") print \"#\" $0; else print }' /etc/fstab | sudo tee /etc/fstab.new >/dev/null "
  + "&& sudo mv /etc/fstab.new /etc/fstab"

/** The same by hand when swap is already off, but listed swap files were not
 *  wiped yet: shred and remove each file named in `/var/lib/swap-off.wipe`,
 *  then delete the list itself. */
export const SWAP_WIPE_COMMAND =
  "sudo sh -c 'set -f; while IFS= read -r f; do [ -f \"$f\" ] || continue; "
  + "shred -n 0 -z \"$f\" && rm -f \"$f\"; done < /var/lib/swap-off.wipe && rm -f /var/lib/swap-off.wipe'"

/** A device path as the server named it, safe to put in a copied command. */
const DEVICE_RE = /^\/dev\/[A-Za-z0-9/_.-]+$/

export function ServerSwapRow({ server, onChange }: { server: ServerView; onChange: (s: ServerView) => void }) {
  const [confirming, setConfirming] = useState(false)
  const [busy, setBusy] = useState(false)
  const [needsRoot, setNeedsRoot] = useState(false)
  // Why the last try changed nothing (not enough memory, the server out of
  // reach): told beside the row, with a way to try again.
  const [failure, setFailure] = useState<unknown>(null)
  const [more, setMore] = useState(false)
  // Partitions still holding what was in swap: told before the row goes.
  const [leftover, setLeftover] = useState<SwapOffView | null>(null)
  // Swap is off, but a turn-off was cut short before its swap files were
  // wiped: running it again finishes them (nothing else changes).
  const unwiped = !server.health.facts?.swap && Boolean(server.health.facts?.swapWipe)
  const turnOff = () => {
    setConfirming(false)
    setBusy(true)
    setFailure(null)
    api.turnOffServerSwap(server.id).then(off => {
      setNeedsRoot(false)
      if (off.partitions.length > 0) setLeftover(off)
      else onChange(off.server)
    }, (e: unknown) => {
      if (e instanceof CoreError && e.code === 'serverNeedsRoot') {
        setNeedsRoot(true)
        setMore(true)
      } else setFailure(e)
    }).finally(() => setBusy(false))
  }
  const manualCommand = unwiped ? SWAP_WIPE_COMMAND : SWAP_OFF_COMMAND
  const toggle = (
    <InlineButton tone="muted" className="align-baseline font-normal underline decoration-dotted underline-offset-2"
      aria-expanded={more} onClick={() => setMore(v => !v)}>
      {more ? t('Less') : t('More')}
    </InlineButton>
  )
  return (
    <SettingsRow title={unwiped ? t('Swap files not wiped yet') : t('Swap is on')}
      icon={<TriangleAlertIcon className="text-warning" />}
      status={failure === null ? undefined : (
        <FailureNote error={failure} wayOut={{ label: t('Retry'), run: () => (unwiped ? turnOff() : setConfirming(true)) }} />
      )}
      description={(
        <span>
          {needsRoot
            ? (
              <VisibleText
                text={unwiped
                  ? t('«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:', { name: server.name })
                  : t('«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:', { name: server.name })}
              />
            )
            : unwiped
              ? t('Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.')
              : t('The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.')}
          {' '}
          {toggle}
        </span>
      )}
      control={
        <Button size="xs" variant="outline" disabled={busy} onClick={() => (unwiped ? turnOff() : setConfirming(true))}>
          {busy ? <Spinner /> : <PowerOffIcon aria-hidden />}
          {unwiped ? t('Finish wiping') : t('Turn swap off')}
        </Button>
      }>
      {more ? (
        <CommandBlock command={manualCommand}
          action={<CopyButton text={manualCommand} label={t('Copy the command')} />} />
      ) : null}
      <ConfirmDialog open={confirming} title={<VisibleText text={t('Turn swap off on «{name}»?', { name: server.name })} />}
        action={t('Turn swap off')} onClose={() => setConfirming(false)} onConfirm={turnOff}>
        {t('The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.')}
      </ConfirmDialog>
      <SwapLeftoverDialog partitions={leftover?.partitions ?? []}
        onClose={() => { if (leftover) onChange(leftover.server); setLeftover(null) }} />
    </SettingsRow>
  )
}

/** Swap is off, but these partitions still hold what was swapped out. */
function SwapLeftoverDialog({ partitions, onClose }: { partitions: string[]; onClose: () => void }) {
  return (
    <Dialog open={partitions.length > 0} onOpenChange={open => { if (!open) onClose() }}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{t('Swap is off')}</DialogTitle>
          <DialogDescription>
            {t('What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-2">
            {partitions.map(device => {
              const command = DEVICE_RE.test(device) ? `sudo dd if=/dev/zero of=${device} bs=1M status=progress` : null
              return command ? (
                <CommandBlock key={device} command={command}
                  action={<CopyButton text={command} label={t('Copy the command')} />} />
              ) : (
                <span key={device} className="font-mono text-xs"><VisibleText text={device} /></span>
              )
            })}
          </div>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
