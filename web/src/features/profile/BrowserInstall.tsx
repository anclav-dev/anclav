/* The browser as an optional part of a profile (ADR 0018): off for a new
   profile. Its tab without it shows one card with «Install browser»; with it,
   «⋯» has «Remove browser». The layer comes with the guest image, so
   installing is a switch: the machine gets it at its next start, and a running
   one asks «Restart now» or «Later» (a disk cannot be added while it runs).
   Removing asks whether the browser's data in the machine goes too. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CloudDownloadIcon, CompassIcon, EllipsisIcon, HardDriveIcon, ServerIcon, Trash2Icon } from 'lucide-react'

import { downloadLine } from '~/features/image'
import { runInTerminal } from '~/features/terminal'
import { api, CoreError, errorMessage, type ImageDownload, type ImageInfo, type ProfileDetail } from '~/shared/api'
import { queueDirectBrowserAutoInstall, startDirectBrowserInstall } from '~/shared/direct-browser-setup'
import { showFailure } from '~/shared/failure-toast'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import {
  AlertDialog, AlertDialogClose, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogPopup,
  AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button, IconButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '~/shared/ui/empty'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { Panel } from '~/shared/ui/panel'
import { Progress } from '~/shared/ui/progress'
import { Spinner } from '~/shared/ui/spinner'

import { BrowserRuntimeNotice } from './BrowserRuntimeNotice'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'
import { openImageSettings, runtimeMissingCopy, useInlineRuntimeDownload } from './useBrowserOneClickInstall'
import { Hint } from '~/shared/ui/hint'

export { BrowserRuntimeNotice }

function defaultLoadImage(): Promise<ImageInfo | null> {
  return api.appSettings().then(s => s.image)
}

/** The Browser tab of a profile without the browser. */
export function BrowserNotInstalled({
  profile: p,
  onChange,
  onInstalledRunning,
  imageOverride,
  loadImage,
  onOpenImageSettings,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  /** Called instead of showing an inner restart dialog when installing on a running machine. */
  onInstalledRunning?: () => void
  /** For tests: pass guest image info directly instead of querying appSettings. */
  imageOverride?: ImageInfo | null
  /** For tests: override how the current guest image is loaded. */
  loadImage?: () => Promise<ImageInfo | null>
  /** For tests or custom navigation; defaults to Settings → Guest image. */
  onOpenImageSettings?: () => void
}) {
  if (p.browserCap === 'onServer') {
    return (
      <Panel flush>
        <Empty size="compact">
          <EmptyHeader>
            <EmptyMedia variant="icon"><ServerIcon /></EmptyMedia>
            <EmptyTitle>{t('Browser is not available on a server')}</EmptyTitle>
            <EmptyDescription>{t('Profiles on a remote server do not have a local browser window.')}</EmptyDescription>
          </EmptyHeader>
        </Empty>
      </Panel>
    )
  }

  if (p.browserCap === 'noLayer' && p.runtimeMode !== 'direct_host') {
    return (
      <BrowserNeedsImage
        profile={p}
        onChange={onChange}
        onInstalledRunning={onInstalledRunning}
        imageOverride={imageOverride}
        loadImage={loadImage}
        onOpenImageSettings={onOpenImageSettings}
      />
    )
  }

  return <BrowserInstallCard profile={p} onChange={onChange} onInstalledRunning={onInstalledRunning} />
}

/** Standard card offering to enable the profile browser (and restart if running). */
function BrowserInstallCard({ profile: p, onChange, onInstalledRunning }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onInstalledRunning?: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [askRestart, setAskRestart] = useState(false)
  const machine = useMachine(p.id, p.state)
  const guard = useEndingGuard(p.id, machine.act, machine.restart)

  const install = () => {
    setBusy(true)
    api.setBrowserInstalled(p.id, true, false).then(next => {
      setBusy(false)
      refreshProfiles()
      if (next.runtimeMode === 'direct_host' && next.state === 'running' && next.browserCap === 'noLayer') {
        startDirectBrowserInstall(next.id, runInTerminal, id => {
          api.getProfile(id).then(onChange, () => {})
        })
      } else if (next.runtimeMode === 'direct_host' && next.state !== 'running') {
        queueDirectBrowserAutoInstall(next.id)
      } else if (next.state === 'running' && next.browserCap === 'needsRestart') {
        if (onInstalledRunning) onInstalledRunning()
        else setAskRestart(true)
      }
      onChange(next)
    }, (e: unknown) => {
      setBusy(false)
      showFailure(errorMessage(e), e)
    })
  }
  return (
    <>
      <Panel flush>
        <Empty size="compact">
          <EmptyHeader>
            <EmptyMedia variant="icon"><CompassIcon /></EmptyMedia>
            <EmptyTitle>{t('The browser is not installed')}</EmptyTitle>
            <EmptyDescription>{t('Browser in the machine’s network, with its own fingerprint: nothing leaks from this computer')}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button disabled={busy} onClick={install}>
              {busy ? <Spinner /> : null}
              {t('Install browser')}
            </Button>
          </EmptyContent>
        </Empty>
      </Panel>
      <ConfirmDialog open={askRestart} title={t('Restart the machine now?')} action={t('Restart now')}
        cancel={t('Later')} onClose={() => setAskRestart(false)} onConfirm={guard.restart}>
        {t('The machine gets the browser when it starts again.')}
      </ConfirmDialog>
      {guard.dialog}
    </>
  )
}

type ImageCheck =
  | { status: 'loading' }
  | { status: 'ready'; image: ImageInfo | null }
  | { status: 'error'; error: unknown }

type SettledImageCheck = { attempt: number; check: Exclude<ImageCheck, { status: 'loading' }> }

function RuntimeDownloadActions({ download, onStart, onCancel, onOpenSettings }: {
  download: ImageDownload | null
  onStart: () => void
  onCancel: () => void
  onOpenSettings: () => void
}) {
  const runningDl = download?.state === 'running' ? download : null
  const dlFraction = runningDl?.step === 'download' && runningDl.total > 0 ? runningDl.done / runningDl.total : null
  const dlError = download?.state === 'failed' ? new CoreError(download.error) : null
  if (runningDl) {
    return (
      <div className="flex w-full max-w-xs flex-col items-center gap-2">
        <span className="text-xs text-muted-foreground">{downloadLine(runningDl)}</span>
        <Progress value={dlFraction} label={t('VM runtime download')} />
        {runningDl.step === 'download' ? (
          <Button size="compact" variant="outline" onClick={onCancel}>{t('Cancel')}</Button>
        ) : null}
      </div>
    )
  }
  return (
    <div className="flex flex-col items-center gap-2">
      {dlError ? <FailureNote error={dlError} wayOut={{ label: t('Retry'), run: onStart }} /> : null}
      <div className="flex flex-wrap items-center justify-center gap-2">
        <Button onClick={onStart}>
          <CloudDownloadIcon aria-hidden />
          {t('Download VM runtime')}
        </Button>
        <Button variant="outline" onClick={onOpenSettings}>
          {t('Open Settings → Machines')}
        </Button>
      </div>
    </div>
  )
}

/** Checks the current bootable guest image when `browserCap === 'noLayer'`:
 *  falls through to normal install if a newer compatible image already carries
 *  the browser layer (e.g. running VM booted from an older image), otherwise
 *  offers 1-click runtime download or Settings → Machines. */
function BrowserNeedsImage({ profile, onChange, onInstalledRunning, imageOverride, loadImage, onOpenImageSettings }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onInstalledRunning?: () => void
  imageOverride?: ImageInfo | null
  loadImage?: () => Promise<ImageInfo | null>
  onOpenImageSettings?: () => void
}) {
  const [attempt, setAttempt] = useState(0)
  const [settled, setSettled] = useState<SettledImageCheck | null>(null)
  const loader = useRef(loadImage ?? defaultLoadImage)
  useEffect(() => { loader.current = loadImage ?? defaultLoadImage })

  useEffect(() => {
    if (imageOverride !== undefined) return
    let active = true
    loader.current().then(
      image => { if (active) setSettled({ attempt, check: { status: 'ready', image } }) },
      (error: unknown) => { if (active) setSettled({ attempt, check: { status: 'error', error } }) },
    )
    return () => { active = false }
  }, [attempt, imageOverride])

  const reload = useCallback(() => setAttempt(n => n + 1), [])
  const onImageDone = useCallback(() => { refreshProfiles(); reload() }, [reload])
  const runtimeDl = useInlineRuntimeDownload(onImageDone)
  const check: ImageCheck = imageOverride !== undefined
    ? { status: 'ready', image: imageOverride }
    : settled?.attempt === attempt
      ? settled.check
      : { status: 'loading' }

  if (check.status === 'loading') {
    return (
      <Panel flush>
        <Empty size="compact" aria-busy="true">
          <EmptyHeader>
            <EmptyMedia variant="icon"><Spinner size="sm" /></EmptyMedia>
            <EmptyTitle>{t('Checking VM runtime…')}</EmptyTitle>
          </EmptyHeader>
        </Empty>
      </Panel>
    )
  }

  if (check.status === 'error') {
    return (
      <Panel flush>
        <Empty size="compact">
          <EmptyHeader>
            <EmptyMedia variant="icon"><HardDriveIcon /></EmptyMedia>
            <EmptyTitle>{t('Could not check the VM runtime')}</EmptyTitle>
            <EmptyDescription>
              <FailureNote error={check.error} wayOut={{ label: t('Retry'), run: reload }} />
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="outline" onClick={onOpenImageSettings ?? openImageSettings}>
              {t('Open Settings → Machines')}
            </Button>
          </EmptyContent>
        </Empty>
      </Panel>
    )
  }

  const { image } = check
  if (image !== null && !image.outdated && image.hasBrowser) {
    return <BrowserInstallCard profile={profile} onChange={onChange} onInstalledRunning={onInstalledRunning} />
  }

  const copy = runtimeMissingCopy(image)
  return (
    <Panel flush>
      <Empty size="compact">
        <EmptyHeader>
          <EmptyMedia variant="icon"><HardDriveIcon /></EmptyMedia>
          <EmptyTitle>{copy.title}</EmptyTitle>
          <EmptyDescription>{copy.description}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <RuntimeDownloadActions
            download={runtimeDl.download}
            onStart={runtimeDl.start}
            onCancel={runtimeDl.cancel}
            onOpenSettings={onOpenImageSettings ?? openImageSettings}
          />
        </EmptyContent>
      </Empty>
    </Panel>
  )
}

/** The tab's «⋯»: «Remove browser», asked first. */
export function BrowserTabMenu({ profile: p, onChange }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
}) {
  const [asking, setAsking] = useState(false)
  const remove = (forgetData: boolean) => {
    setAsking(false)
    api.setBrowserInstalled(p.id, false, forgetData).then(next => {
      onChange(next)
      refreshProfiles()
    }, (e: unknown) => showError(e))
  }
  return (
    <>
      <Menu>
        <MenuTrigger render={<IconButton label={t('More for the browser')} size="icon-sm" variant="outline" />}>
          <EllipsisIcon aria-hidden />
        </MenuTrigger>
        <MenuPopup align="end">
          <MenuItem variant="destructive" onClick={() => setAsking(true)}>
            <Trash2Icon aria-hidden />
            {t('Remove browser…')}
          </MenuItem>
        </MenuPopup>
      </Menu>
      <AlertDialog open={asking} onOpenChange={open => { if (!open) setAsking(false) }}>
        <AlertDialogPopup>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('Remove the browser?')}</AlertDialogTitle>
            <AlertDialogDescription>
              {t('The machine is without it from its next start. Its data in the machine (sign-ins, cookies, history) can stay, for when it is installed again.')}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogClose render={<Button variant="outline" />}>{t('Cancel')}</AlertDialogClose>
            <Hint text={t('Remove the browser; sign-ins, cookies and history stay for later')}>
              <Button variant="outline" onClick={() => remove(false)}>{t('Keep its data')}</Button>
            </Hint>
            <Hint text={t('Remove the browser and erase its sign-ins, cookies and history')}>
              <Button variant="destructive" onClick={() => remove(true)}>{t('Delete its data')}</Button>
            </Hint>
          </AlertDialogFooter>
        </AlertDialogPopup>
      </AlertDialog>
    </>
  )
}
