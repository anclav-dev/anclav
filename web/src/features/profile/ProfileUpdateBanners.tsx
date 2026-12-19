/* Outdated server-part and local guest-image update banners shown directly
   inside an opened profile workspace (`ProfileHeader`). */
import { useEffect, useRef, useState } from 'react'
import { DownloadIcon, TriangleAlertIcon } from 'lucide-react'

import { shellRuns } from '~/features/terminal'
import { api, errorMessage, type ProfileDetail, type ServerInstallEvent } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useImageUpdate } from '~/shared/image-update-store'
import { refreshProfiles } from '~/shared/profiles-store'
import { openServerSettings } from '~/shared/server-update-nav'
import { Alert, AlertAction, AlertDescription, AlertTitle } from '~/shared/ui/alert'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { machineWorks } from './machine-work'

function installStepText(e: ServerInstallEvent | null): string {
  if (!e) return t('Checking the server…')
  switch (e.step) {
    case 'checking': return t('Checking the server…')
    case 'uploading': return e.total > 0
      ? t('Uploading: {n}%', { n: String(Math.floor((e.sent * 100) / e.total)) })
      : t('Uploading…')
    case 'unpacking': return t('Unpacking…')
    case 'installing': return t('Installing…')
  }
}

function ServerPartUpdateConfirmDialog({
  open,
  profile,
  onClose,
  onConfirm,
}: {
  open: boolean
  profile: ProfileDetail
  onClose: () => void
  onConfirm: () => void
}) {
  const activeShell = open && shellRuns(profile.id)
  const activeWork = open && machineWorks(profile.id)
  const activeNote = activeShell && activeWork
    ? t('The running terminal and active task will stop.')
    : activeShell
      ? t('The running terminal will stop.')
      : activeWork
        ? t('The active task will stop.')
        : null
  return (
    <ConfirmDialog
      open={open}
      title={t('Update server part and restart machine?')}
      action={t('Update & restart')}
      onClose={onClose}
      onConfirm={onConfirm}
    >
      <>
        {t('This updates the server part to {version} and restarts {name} automatically right after.', {
          version: profile.serverPartUpdate ?? '',
          name: profile.name,
        })}
        {activeNote ? ` ${activeNote}` : null}
      </>
    </ConfirmDialog>
  )
}

function useServerPartInstall(
  profileId: string,
  serverId: string | undefined,
  onUpdated?: (next: ProfileDetail) => void,
) {
  const [updatingServerId, setUpdatingServerId] = useState<string | null>(null)
  const [step, setStep] = useState<ServerInstallEvent | null>(null)
  const mountedRef = useRef(true)
  const activeProfileIdRef = useRef(profileId)
  const onUpdatedRef = useRef(onUpdated)
  const updating = Boolean(serverId && updatingServerId === serverId)
  const activeStep = serverId && step?.id === serverId ? step : null

  useEffect(() => {
    activeProfileIdRef.current = profileId
    onUpdatedRef.current = onUpdated
  })

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => {
    if (!updating || !serverId) return
    return api.onServerInstall(e => {
      if (mountedRef.current && e.id === serverId) setStep(e)
    })
  }, [updating, serverId])

  const startInstall = (restartAfter: boolean, restartFn?: () => void) => {
    if (!serverId || updating) return
    const targetServerId = serverId
    const targetProfileId = profileId
    setUpdatingServerId(targetServerId)
    setStep(null)
    api.installServer(targetServerId).then(
      () => {
        showToast(
          restartAfter ? t('Server part updated. Restarting machine…') : t('Server part updated.'),
          'success',
        )
        refreshProfiles()
        if (mountedRef.current && activeProfileIdRef.current === targetProfileId) {
          void api.getProfile(targetProfileId).then(next => {
            if (mountedRef.current && activeProfileIdRef.current === targetProfileId) {
              onUpdatedRef.current?.(next)
            }
          }, () => {})
        }
        if (restartAfter) restartFn?.()
      },
      (e: unknown) => {
        showError(e)
      },
    ).finally(() => {
      if (!mountedRef.current) return
      setUpdatingServerId(prev => (prev === targetServerId ? null : prev))
      setStep(prev => (prev?.id === targetServerId ? null : prev))
    })
  }

  return { updating, activeStep, startInstall }
}

/** Outdated remote server-part banner with 1-click update right in the profile workspace. */
export function ServerPartUpdateBanner({
  profile,
  running = false,
  busy = false,
  onRestart,
  onUpdated,
}: {
  profile: ProfileDetail
  running?: boolean
  busy?: boolean
  onRestart?: () => void
  onUpdated?: (next: ProfileDetail) => void
}) {
  const [confirmProfileId, setConfirmProfileId] = useState<string | null>(null)
  const serverId = profile.serverId
  const { updating, activeStep, startInstall } = useServerPartInstall(profile.id, serverId, onUpdated)
  const confirming = running && confirmProfileId === profile.id

  if (profile.location !== 'server' || !profile.serverPartUpdate) return null

  const canDirectInstall = Boolean(serverId)
  const handleUpdate = () => {
    if (busy || updating) return
    if (!canDirectInstall || !serverId) {
      openServerSettings(serverId ?? profile.serverName)
      return
    }
    if (running) {
      setConfirmProfileId(profile.id)
      return
    }
    startInstall(false)
  }

  return (
    <>
      <Alert variant="warning" data-server-part-update-banner>
        <TriangleAlertIcon aria-hidden />
        <AlertTitle>
          {t('Server part update available ({version})', { version: profile.serverPartUpdate })}
        </AlertTitle>
        <AlertDescription>
          {updating
            ? installStepText(activeStep)
            : profile.serverPartInstalled
              ? t('Installed: {installed}. Update before restarting this machine.', { installed: profile.serverPartInstalled })
              : t('Update the server part to match this version of anclav.')}
        </AlertDescription>
        <AlertAction>
          {canDirectInstall ? (
            <Button size="xs" variant="outline" disabled={updating || busy} onClick={handleUpdate}>
              {updating ? <Spinner /> : <DownloadIcon aria-hidden />}
              {updating ? t('Updating…') : t('Update server')}
            </Button>
          ) : (
            <Button size="xs" variant="outline" onClick={() => openServerSettings(serverId ?? profile.serverName)}>
              {t('Open servers')}
            </Button>
          )}
        </AlertAction>
      </Alert>
      <ServerPartUpdateConfirmDialog
        open={confirming}
        profile={profile}
        onClose={() => setConfirmProfileId(null)}
        onConfirm={() => { if (!busy) startInstall(true, onRestart) }}
      />
    </>
  )
}

/** Newer published guest-image banner shown in local profile workspaces. */
export function LocalImageOfferBanner({ profile }: { profile: ProfileDetail }) {
  const imageUpdate = useImageUpdate()
  if (profile.location !== 'local') return null
  const { state } = imageUpdate
  if (state.phase === 'idle') return null

  const downloading = state.phase === 'downloading'
  const failed = state.phase === 'failed'
  const canCancel = downloading && state.step === 'download'
  const pct = downloading && state.total > 0
    ? Math.max(0, Math.min(100, Math.round((state.done / state.total) * 100)))
    : 0
  const title = downloading
    ? state.step === 'check'
      ? t('Verifying image…')
      : state.step === 'import'
        ? t('Installing image…')
        : t('Downloading system image ({pct}%)', { pct })
    : failed
      ? t('Image update failed')
      : t('A newer system image is available')

  return (
    <Alert variant={failed ? 'error' : 'warning'} data-image-update-banner>
      <TriangleAlertIcon aria-hidden />
      <AlertTitle>{title}</AlertTitle>
      <AlertDescription>
        {downloading
          ? t('The update installs in the background. Restart running machines afterward to apply it.')
          : failed
            ? <VisibleText text={errorMessage(state.error)} />
            : t('Download the latest VM runtime image, then restart this machine to apply it.')}
      </AlertDescription>
      {!downloading || canCancel ? (
        <AlertAction>
          {canCancel ? (
            <Button size="xs" variant="outline" onClick={() => { void imageUpdate.cancelDownload() }}>
              {t('Cancel')}
            </Button>
          ) : (
            <Button size="xs" variant="outline" onClick={() => { void imageUpdate.startDownload() }}>
              <DownloadIcon aria-hidden />
              {failed ? t('Retry') : t('Update image')}
            </Button>
          )}
        </AlertAction>
      ) : null}
    </Alert>
  )
}
