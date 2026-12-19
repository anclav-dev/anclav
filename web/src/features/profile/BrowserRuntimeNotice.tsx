/* Inline runtime-missing notice for BrowserSettings when a profile already has
   the browser enabled, but the current VM runtime is missing, outdated, or
   lacks the browser layer (or a Direct VPS lacks Camoufox/Xvnc). */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CircleAlertIcon, CloudDownloadIcon, CompassIcon } from 'lucide-react'

import { downloadLine } from '~/features/image'
import { runInTerminal } from '~/features/terminal'
import { api, CoreError, type ImageInfo, type ProfileDetail } from '~/shared/api'
import { useDirectBrowserInstall } from '~/shared/direct-browser-setup'
import { t } from '~/shared/i18n'
import { refreshProfiles, useProfileSummary } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Alert, AlertAction, AlertDescription, AlertTitle } from '~/shared/ui/alert'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { Progress } from '~/shared/ui/progress'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'

import { openImageSettings, runtimeMissingCopy, useInlineRuntimeDownload } from './useBrowserOneClickInstall'

export function BrowserRuntimeNotice({ profileId, isDirectHost, onChange }: {
  profileId: string
  isDirectHost?: boolean
  onChange: (next: ProfileDetail) => void
}) {
  const summary = useProfileSummary(profileId)
  const directHost = isDirectHost ?? summary?.runtimeMode === 'direct_host'
  if (directHost) {
    if (summary?.browserCap && summary.browserCap !== 'noLayer') return null
    return <DirectHostBrowserNotice profileId={profileId} running={summary?.state === 'running'} onChange={onChange} />
  }
  return <VmRuntimeBrowserNotice profileId={profileId} onChange={onChange} />
}

function DirectHostBrowserNotice({ profileId, running, onChange }: {
  profileId: string
  running: boolean
  onChange: (next: ProfileDetail) => void
}) {
  const activeRef = useRef(true)
  const profileIdRef = useRef(profileId)
  const onChangeRef = useRef(onChange)
  useEffect(() => { onChangeRef.current = onChange })
  useEffect(() => {
    activeRef.current = true
    profileIdRef.current = profileId
    return () => { activeRef.current = false }
  }, [profileId])

  const onInstalled = useCallback((id: string) => {
    api.getProfile(id).then(next => {
      if (activeRef.current && profileIdRef.current === id) onChangeRef.current(next)
    }, () => {})
  }, [])
  const vps = useDirectBrowserInstall(profileId, runInTerminal, onInstalled)

  return (
    <Alert variant="warning" data-browser-runtime-notice>
      <CircleAlertIcon />
      <AlertTitle>{t('Browser setup required on this VPS')}</AlertTitle>
      <AlertDescription>
        <div className="flex flex-col gap-2">
          <span>{t('Installs the isolated browser and its components on this VPS.')}</span>
          {vps.error ? <FailureNote error={vps.error} showDetail wayOut={{ label: t('Retry'), run: vps.install }} /> : null}
        </div>
      </AlertDescription>
      <AlertAction>
        {!running ? (
          <StartButton size="compact" variant="outline" onClick={() => { startMachineWithCheck(profileId).catch(showError) }} />
        ) : (
          <Button size="compact" disabled={vps.installing} onClick={vps.install}>
            {vps.installing ? <Spinner /> : <CompassIcon aria-hidden />}
            {vps.installing ? t('Installing browser…') : t('Install browser')}
          </Button>
        )}
      </AlertAction>
    </Alert>
  )
}

function VmRuntimeBrowserNotice({ profileId, onChange }: {
  profileId: string
  onChange: (next: ProfileDetail) => void
}) {
  const [image, setImage] = useState<ImageInfo | null | undefined>(undefined)
  const activeRef = useRef(true)
  const profileIdRef = useRef(profileId)
  const onChangeRef = useRef(onChange)

  useEffect(() => { onChangeRef.current = onChange })
  useEffect(() => {
    activeRef.current = true
    profileIdRef.current = profileId
    api.appSettings().then(
      s => { if (activeRef.current && profileIdRef.current === profileId) setImage(s.image) },
      () => { if (activeRef.current && profileIdRef.current === profileId) setImage(null) },
    )
    return () => { activeRef.current = false }
  }, [profileId])

  const onImageDone = useCallback(() => {
    const id = profileIdRef.current
    refreshProfiles()
    api.appSettings().then(s => {
      if (activeRef.current && profileIdRef.current === id) setImage(s.image)
    }, () => {})
    api.getProfile(id).then(next => {
      if (activeRef.current && profileIdRef.current === id) onChangeRef.current(next)
    }, () => {})
  }, [])
  const runtimeDl = useInlineRuntimeDownload(onImageDone)
  const runningDl = runtimeDl.download?.state === 'running' ? runtimeDl.download : null
  const dlFraction = runningDl?.step === 'download' && runningDl.total > 0 ? runningDl.done / runningDl.total : null
  const dlError = runtimeDl.download?.state === 'failed' ? new CoreError(runtimeDl.download.error) : null

  if (image === undefined) return null
  if (image !== null && !image.outdated && image.hasBrowser) return null
  const copy = runtimeMissingCopy(image)

  return (
    <Alert variant="warning" data-browser-runtime-notice>
      <CircleAlertIcon />
      <AlertTitle>{copy.title}</AlertTitle>
      <AlertDescription>
        <div className="flex flex-col gap-2">
          <span>{copy.description}</span>
          {runningDl ? (
            <div className="flex flex-col gap-1.5">
              <span className="text-xs text-muted-foreground">{downloadLine(runningDl)}</span>
              <Progress value={dlFraction} label={t('VM runtime download')} />
            </div>
          ) : null}
          {dlError ? <FailureNote error={dlError} wayOut={{ label: t('Retry'), run: runtimeDl.start }} /> : null}
        </div>
      </AlertDescription>
      <AlertAction>
        {runningDl ? (
          runningDl.step === 'download' ? (
            <Button size="compact" variant="outline" onClick={runtimeDl.cancel}>{t('Cancel')}</Button>
          ) : null
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            <Button size="compact" onClick={runtimeDl.start}>
              <CloudDownloadIcon aria-hidden />
              {t('Download VM runtime')}
            </Button>
            <Button size="compact" variant="outline" onClick={openImageSettings}>
              {t('Open Settings → Machines')}
            </Button>
          </div>
        )}
      </AlertAction>
    </Alert>
  )
}
