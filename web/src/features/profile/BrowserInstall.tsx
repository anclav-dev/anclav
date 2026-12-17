/* The browser as an optional part of a profile (ADR 0018): off for a new
   profile. Its tab without it shows one card with «Install browser»; with it,
   «⋯» has «Remove browser». The layer comes with the guest image, so
   installing is a switch: the machine gets it at its next start, and a running
   one asks «Restart now» or «Later» (a disk cannot be added while it runs).
   Removing asks whether the browser's data in the machine goes too. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CompassIcon, EllipsisIcon, HardDriveIcon, ServerIcon, Trash2Icon } from 'lucide-react'

import { api, errorMessage, type ImageInfo, type ProfileDetail } from '~/shared/api'
import { showFailure } from '~/shared/failure-toast'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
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
import { Spinner } from '~/shared/ui/spinner'

import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'
import { Hint } from '~/shared/ui/hint'

const IMAGE_SETTINGS_HASH = '#settings/machines'

function openImageSettings() {
  requestSpotlight('settings:guest-image')
  window.location.hash = IMAGE_SETTINGS_HASH
}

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

  if (p.browserCap === 'noLayer') {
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
      if (next.state === 'running' && next.browserCap === 'needsRestart') {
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

/** Checks the current bootable guest image when `browserCap === 'noLayer'`:
 *  falls through to normal install if a newer compatible image already carries
 *  the browser layer (e.g. running VM booted from an older image), otherwise
 *  guides the user to Settings → Guest image. */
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
  useEffect(() => {
    loader.current = loadImage ?? defaultLoadImage
  })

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

  const copy = image === null
    ? {
        title: t('Install a VM runtime first'),
        description: t('The browser comes with the VM runtime. Download or import one in Settings first.'),
      }
    : image.outdated
      ? {
          title: t('Update the VM runtime first'),
          description: t('The installed VM runtime is for another version of anclav. Download or import a matching one in Settings.'),
        }
      : {
          title: t('The VM runtime has no Browser component'),
          description: t('The installed VM runtime does not include the Browser component. Download or import a VM runtime with the Browser component in Settings.'),
        }
  return (
    <Panel flush>
      <Empty size="compact">
        <EmptyHeader>
          <EmptyMedia variant="icon"><HardDriveIcon /></EmptyMedia>
          <EmptyTitle>{copy.title}</EmptyTitle>
          <EmptyDescription>{copy.description}</EmptyDescription>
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
