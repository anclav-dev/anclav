/* Action-oriented «Transfer account» modal opened from a profile's Browser area:
   - Surfaces any staged pending transfer immediately for 1-click «Review & import»;
   - Inspects live Native Messaging helper status via `api.nativeHostStatus`;
   - Offers direct Reveal extension folder + inline Extension ID install when disconnected,
     or green Connected status + 2-step guide + 1-click Start machine when connected. */
import { useEffect, useState } from 'react'
import {
  AlertCircleIcon, ArrowRightIcon, CheckCircle2Icon, FolderOpenIcon, SettingsIcon,
} from 'lucide-react'

import {
  api, errorMessage, type NativeHostStatus, type PendingTransferSummary, type ProfileDetail,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { Input } from '~/shared/ui/input'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { usePendingTransfers } from './pending-store'
import {
  initialChromeId, isHelperConnected, isValidChromeId, normalizeChromeId,
} from './transfer-compare'

function PendingTransferShortcut({ item, onReview }: {
  item: PendingTransferSummary
  onReview: (id: string) => void
}) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-md bg-secondary px-3 py-2.5">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-xs font-medium text-foreground">{t('Staged session ready')}</span>
        <span className="flex items-center gap-1.5 truncate text-xs text-muted-foreground">
          {item.primaryDomain ? (
            <span className="truncate font-mono"><VisibleText text={item.primaryDomain} /></span>
          ) : null}
          <span className="shrink-0 tabular-nums">
            · {tn(item.cookieCount, { one: '{n} cookie', other: '{n} cookies' })}
          </span>
        </span>
      </div>
      <Button size="xs" variant="default" onClick={() => onReview(item.id)}>
        {t('Review & import')}
        <ArrowRightIcon aria-hidden />
      </Button>
    </div>
  )
}

function HelperSetupBody({ status, chromeId, busy, revealing, installError, onChromeIdChange, onReveal, onInstall }: {
  status: NativeHostStatus
  chromeId: string
  busy: boolean
  revealing: boolean
  installError: string | null
  onChromeIdChange: (v: string) => void
  onReveal: () => void
  onInstall: () => void
}) {
  const invalid = !isValidChromeId(chromeId)
  return (
    <div className="flex flex-col gap-4">
      <p className="text-xs text-muted-foreground">
        {t('The local browser extension transfers active sign-in cookies and browser hints straight into this profile with zero cloud or network servers.')}
      </p>
      <div className="flex flex-col divide-y divide-border/60 border-t border-border/60">
        <div className="flex flex-col gap-2 py-3">
          <span className="text-xs font-medium text-foreground tabular-nums">
            {t('1. Load the extension in your browser')}
          </span>
          <p className="text-xs text-muted-foreground">
            {t('Open chrome://extensions (or brave://extensions), enable Developer mode, click Load unpacked, and select the extension folder.')}
          </p>
          <div>
            <Button size="xs" variant="outline" disabled={!status.extensionAvailable || revealing} onClick={onReveal}>
              {revealing ? <Spinner /> : <FolderOpenIcon aria-hidden />}
              {t('Reveal extension folder')}
            </Button>
          </div>
        </div>
        <div className="flex flex-col gap-2 pt-3">
          <span className="text-xs font-medium text-foreground tabular-nums">
            {t('2. Connect the local helper')}
          </span>
          <p className="text-xs text-muted-foreground">
            {t('Paste the 32-character extension ID from chrome://extensions (or leave empty for Firefox only).')}
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <Input
              font="mono"
              size="compact"
              maxLength={64}
              className="min-w-0 flex-1"
              value={chromeId}
              disabled={busy}
              aria-label={t('Chrome / Brave extension ID')}
              aria-invalid={invalid || undefined}
              placeholder="abcdefghijklmnopabcdefghijklmnop"
              onChange={e => onChromeIdChange(e.currentTarget.value)}
            />
            <Button
              size="xs"
              variant="default"
              disabled={busy || !status.cliReady || invalid}
              onClick={onInstall}
            >
              {busy ? <Spinner /> : null}
              {t('Install helper')}
            </Button>
          </div>
          {invalid ? (
            <span role="alert" className="text-xs text-destructive-foreground">
              {t('Enter 32 lowercase letters from a to p, or leave empty.')}
            </span>
          ) : null}
          {installError ? (
            <Alert variant="error">
              <AlertCircleIcon />
              <AlertDescription><VisibleText text={installError} /></AlertDescription>
            </Alert>
          ) : null}
        </div>
      </div>
    </div>
  )
}

function HelperConnectedBody({ profile, starting, onStartMachine }: {
  profile: ProfileDetail
  starting: boolean
  onStartMachine: () => void
}) {
  const stopped = profile.state === 'stopped' || profile.state === 'failed'
  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center gap-2">
        <Badge variant="success">
          <CheckCircle2Icon aria-hidden />
          {t('Extension helper connected')}
        </Badge>
      </div>
      <ol className="flex flex-col gap-2 border-t border-border/60 pt-3 text-xs text-muted-foreground">
        <li className="flex gap-2">
          <span className="w-4 shrink-0 text-foreground tabular-nums">1.</span>
          <span>{t('Open the signed-in site in your regular browser.')}</span>
        </li>
        <li className="flex gap-2">
          <span className="w-4 shrink-0 text-foreground tabular-nums">2.</span>
          <span>{t('Click the anclav icon on the browser toolbar and choose Review in anclav.')}</span>
        </li>
      </ol>
      {stopped ? (
        <div className="flex items-center justify-between gap-3 border-t border-border/60 pt-3">
          <span className="text-xs text-muted-foreground">
            {t('This profile is stopped. Start it so it is ready for cookie import.')}
          </span>
          <StartButton size="xs" variant="outline" busy={starting} disabled={starting} onClick={onStartMachine}>
            {t('Start machine')}
          </StartButton>
        </div>
      ) : null}
    </div>
  )
}

function useHelperStatus(open: boolean) {
  const [status, setStatus] = useState<NativeHostStatus | null>(null)
  const [statusError, setStatusError] = useState<string | null>(null)
  const [chromeId, setChromeId] = useState('')
  const [installError, setInstallError] = useState<string | null>(null)
  const [reloadTick, setReloadTick] = useState(0)

  useEffect(() => {
    if (!open) return
    let active = true
    api.nativeHostStatus().then(
      next => {
        if (!active) return
        setStatus(next)
        setStatusError(null)
        setChromeId(initialChromeId(next))
        setInstallError(null)
      },
      err => {
        if (!active) return
        setStatusError(errorMessage(err))
      },
    )
    return () => { active = false }
  }, [open, reloadTick])

  const retry = () => {
    setStatusError(null)
    setStatus(null)
    setReloadTick(n => n + 1)
  }

  return { status, setStatus, statusError, retry, chromeId, setChromeId, installError, setInstallError }
}

export function TransferAccountDialog({
  open, profile, onOpenChange, onReviewTransfer, onOpenExtensionSettings,
}: {
  open: boolean
  profile: ProfileDetail
  onOpenChange: (open: boolean) => void
  onReviewTransfer: (transferId: string, profileId: string) => void
  onOpenExtensionSettings: () => void
}) {
  const pending = usePendingTransfers()
  const helper = useHelperStatus(open)
  const [installing, setInstalling] = useState(false)
  const [revealing, setRevealing] = useState(false)
  const [starting, setStarting] = useState(false)

  const connected = helper.status ? isHelperConnected(helper.status) : false
  const newestPending = pending[0] ?? null

  const reveal = () => {
    setRevealing(true)
    api.revealExtensionFolder().catch(showError).finally(() => setRevealing(false))
  }

  const install = () => {
    if (!helper.status || !helper.status.cliReady || !isValidChromeId(helper.chromeId)) return
    setInstalling(true)
    helper.setInstallError(null)
    api.installNativeHost(normalizeChromeId(helper.chromeId), null)
      .then(
        next => { helper.setStatus(next); showToast(t('Browser extension helper installed'), 'success') },
        err => helper.setInstallError(errorMessage(err)),
      )
      .finally(() => setInstalling(false))
  }

  const startMachine = () => {
    setStarting(true)
    startMachineWithCheck(profile.id).catch(showError).finally(() => setStarting(false))
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Transfer account')}</DialogTitle>
          <DialogDescription>
            <VisibleText text={t('Move a signed-in browser session from this computer into {name}.', { name: profile.name })} />
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-4">
            {newestPending ? (
              <PendingTransferShortcut item={newestPending}
                onReview={id => { onOpenChange(false); onReviewTransfer(id, profile.id) }} />
            ) : null}
            {helper.statusError ? (
              <Alert variant="error">
                <AlertCircleIcon />
                <AlertDescription>
                  <span className="flex flex-wrap items-center justify-between gap-2">
                    <VisibleText text={helper.statusError} />
                    <Button size="xs" variant="outline" onClick={helper.retry}>{t('Retry')}</Button>
                  </span>
                </AlertDescription>
              </Alert>
            ) : !helper.status ? (
              <div role="status" aria-busy="true" aria-label={t('Loading')} className="flex flex-col gap-3">
                <Skeleton shape="control" className="h-5 w-44" />
                <div className="flex flex-col divide-y divide-border/60 border-t border-border/60">
                  <div className="space-y-1.5 py-3">
                    <Skeleton className="h-3 w-48" />
                    <Skeleton className="h-2.5 w-full" />
                    <Skeleton shape="control" className="mt-1 h-6 w-36" />
                  </div>
                  <div className="space-y-1.5 pt-3">
                    <Skeleton className="h-3 w-40" />
                    <Skeleton className="h-2.5 w-5/6" />
                  </div>
                </div>
              </div>
            ) : connected ? (
              <HelperConnectedBody profile={profile} starting={starting} onStartMachine={startMachine} />
            ) : (
              <HelperSetupBody status={helper.status} chromeId={helper.chromeId} busy={installing} revealing={revealing}
                installError={helper.installError} onReveal={reveal} onInstall={install}
                onChromeIdChange={v => { helper.setChromeId(v); if (helper.installError) helper.setInstallError(null) }} />
            )}
          </div>
        </DialogPanel>
        <DialogFooter>
          <div className="flex flex-wrap items-center gap-2">
            {connected && helper.status?.extensionAvailable ? (
              <Button size="xs" variant="outline" disabled={revealing} onClick={reveal}>
                {revealing ? <Spinner /> : <FolderOpenIcon aria-hidden />}
                {t('Reveal extension folder')}
              </Button>
            ) : null}
            <Button size="xs" variant="ghost" onClick={() => { onOpenChange(false); onOpenExtensionSettings() }}>
              <SettingsIcon aria-hidden />
              {connected ? t('Extension settings') : t('Open extension settings')}
            </Button>
          </div>
          <DialogClose render={<Button size="xs" variant="outline" className="ms-auto" />}>{t('Close')}</DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
