/* Settings → Guest image: checks GitHub Releases directly from this computer
   for a newer Camoufox browser build, supports 1-click download & install with
   live progress and cooperative cancel right from the row or the changelog
   dialog, and renders untrusted remote text through `VisibleText`. */
import { useCallback, useState } from 'react'
import { GlobeIcon } from 'lucide-react'

import { api, errorMessage, type BrowserUpdateCheck } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Progress } from '~/shared/ui/progress'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import type { ImageDownloadState } from '~/features/image'
import { BrowserChangelogDialogView, ManagedBrowserChangelogDialog } from './BrowserChangelogDialog'
import {
  browserDownloadError,
  browserDownloadLine,
  useBrowserUpdateDownload,
  type BrowserUpdateDownloadApi,
  type BrowserUpdateDownloadState,
} from './use-browser-update'

const PINNED_CAMOUFOX_TAG = 'v159.0-beta.43'

export function BrowserUpdateRow({
  currentVersion = PINNED_CAMOUFOX_TAG,
  browserInstalledInImage = true,
  onImageInstalled,
  imageDownload,
  checkRelease = api.checkBrowserUpdate,
  downloadUpdate,
  cancelDownload,
  getDownloadStatus,
  onProgress,
}: {
  currentVersion?: string
  browserInstalledInImage?: boolean
  onImageInstalled: () => void
  /** Shared image download state lifted by `ImageSettings`; falls back to a local hook in isolated tests. */
  imageDownload?: ImageDownloadState
  /** Override for deterministic unit tests; defaults to `api.checkBrowserUpdate`. */
  checkRelease?: () => Promise<BrowserUpdateCheck>
} & BrowserUpdateDownloadApi) {
  const [checking, setChecking] = useState(false)
  const [result, setResult] = useState<BrowserUpdateCheck | null>(null)
  const [failure, setFailure] = useState<unknown>(null)
  const [changelogOpen, setChangelogOpen] = useState(false)
  const [seenVersion, setSeenVersion] = useState(currentVersion)
  const [installedTag, setInstalledTag] = useState<string | null>(null)

  const handleCompleted = useCallback((tag: string) => {
    setInstalledTag(tag)
    setResult(prev => (prev ? {
      ...prev,
      currentTag: tag,
      updateAvailable: false,
      overrideInstalled: true,
      overrideTag: tag,
    } : null))
    onImageInstalled()
  }, [onImageInstalled])

  const browserDownload = useBrowserUpdateDownload(handleCompleted, {
    downloadUpdate,
    cancelDownload,
    getDownloadStatus,
    onProgress,
    expectedTag: result?.latestTag,
  })

  // Clear stale check results when an external image install changes the version.
  if (seenVersion !== currentVersion) {
    setSeenVersion(currentVersion)
    if (installedTag !== currentVersion) {
      setResult(null)
      setFailure(null)
      setInstalledTag(null)
      setChangelogOpen(false)
    }
  }

  const check = () => {
    setChecking(true)
    setFailure(null)
    browserDownload.clearNotice()
    checkRelease()
      .then(res => {
        setResult(res)
        if (res.updateAvailable) setInstalledTag(null)
      }, err => { setResult(null); setFailure(err) })
      .finally(() => setChecking(false))
  }

  const running = browserDownload.progress?.state === 'running' ? browserDownload.progress : null
  const downloadFailure = browserDownloadError(browserDownload.progress, browserDownload.startError)
  const shownVersion = installedTag ?? result?.currentTag ?? currentVersion
  const hasBrowserLayer = result?.browserInstalledInImage ?? browserInstalledInImage
  const upToDate = (result !== null && !result.updateAvailable) || installedTag !== null
  const updateAvailable = result !== null && result.updateAvailable
  const canDownload = updateAvailable && result.hasArm64Asset

  return (
    <>
      <SettingsRow
        title={t('Isolated Browser')}
        icon={<GlobeIcon />}
        description={describeRow(result, failure, installedTag, hasBrowserLayer, browserDownload)}
        status={renderRowStatus(result, updateAvailable, running, () => setChangelogOpen(true))}
        control={renderRowControls({
          shownVersion,
          upToDate,
          updateAvailable,
          canDownload,
          checking,
          running: Boolean(running),
          downloadFailed: Boolean(downloadFailure),
          browserDownload,
          onCheck: check,
        })}
      />
      {result && (updateAvailable || changelogOpen || browserDownload.progress?.state === 'done') ? (
        imageDownload ? (
          <BrowserChangelogDialogView
            open={changelogOpen}
            release={result}
            image={imageDownload}
            browserDownload={browserDownload}
            onClose={() => setChangelogOpen(false)}
          />
        ) : (
          <ManagedBrowserChangelogDialog
            open={changelogOpen}
            release={result}
            browserDownload={browserDownload}
            onClose={() => setChangelogOpen(false)}
            onImageInstalled={onImageInstalled}
          />
        )
      ) : null}
    </>
  )
}

function renderRowStatus(
  result: BrowserUpdateCheck | null,
  updateAvailable: boolean,
  running: Extract<BrowserUpdateDownloadState['progress'], { state: 'running' }> | null,
  onOpenChangelog: () => void,
) {
  if (running) {
    return (
      <div className="flex flex-col gap-1.5">
        <span className="text-xs text-muted-foreground">{browserDownloadLine(running)}</span>
        <Progress
          value={running.total > 0 && running.done < running.total ? running.done / running.total : null}
          label={t('Isolated Browser download')}
        />
      </div>
    )
  }
  if (!updateAvailable || !result) return null
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Badge variant="info" size="sm">
        {t('Update available')} · <VisibleText text={result.latestTag} />
      </Badge>
      <InlineButton tone="muted" className="text-xs" onClick={onOpenChangelog}>
        {t('View changelog')}
      </InlineButton>
      {!result.hasArm64Asset ? (
        <span className="text-2xs text-muted-foreground">
          {t('A Linux arm64 asset is not attached to this release yet.')}
        </span>
      ) : null}
    </div>
  )
}

function renderRowControls({
  shownVersion,
  upToDate,
  updateAvailable,
  canDownload,
  checking,
  running,
  downloadFailed,
  browserDownload,
  onCheck,
}: {
  shownVersion: string
  upToDate: boolean
  updateAvailable: boolean
  canDownload: boolean
  checking: boolean
  running: boolean
  downloadFailed: boolean
  browserDownload: BrowserUpdateDownloadState
  onCheck: () => void
}) {
  if (running) {
    return (
      <Button size="xs" variant="outline" onClick={browserDownload.cancel}>
        {t('Cancel')}
      </Button>
    )
  }
  return (
    <>
      {!upToDate && !updateAvailable ? (
        <span className="font-mono text-xs text-muted-foreground">{shownVersion}</span>
      ) : null}
      {canDownload ? (
        <Button size="xs" disabled={browserDownload.starting} onClick={browserDownload.start}>
          {browserDownload.starting ? <Spinner /> : null}
          {downloadFailed ? t('Retry') : t('Download & install')}
        </Button>
      ) : downloadFailed ? (
        <Button size="xs" disabled={browserDownload.starting} onClick={browserDownload.start}>
          {browserDownload.starting ? <Spinner /> : null}
          {t('Retry')}
        </Button>
      ) : null}
      <Button size="xs" variant="ghost" disabled={checking} onClick={onCheck}>
        {checking ? <Spinner /> : null}
        {t('Check for updates')}
      </Button>
    </>
  )
}

function describeRow(
  result: BrowserUpdateCheck | null,
  failure: unknown,
  installedTag: string | null,
  hasBrowserLayer: boolean,
  browserDownload: BrowserUpdateDownloadState,
) {
  const dlErr = browserDownloadError(browserDownload.progress, browserDownload.startError)
  if (dlErr) {
    return <span className="text-destructive-foreground">{dlErr}</span>
  }
  if (failure) {
    return <span className="text-destructive-foreground">{errorMessage(failure)}</span>
  }
  if (browserDownload.progress?.state === 'cancelled') {
    return t('The Isolated Browser download was cancelled.')
  }
  if (installedTag) {
    const base = t('Up to date · {version}', { version: installedTag })
    const note = hasBrowserLayer
      ? t('Isolated Browser {version} is installed and will be used the next time a machine starts.', { version: installedTag })
      : t('Isolated Browser {version} is downloaded and will be used once a VM runtime with the Browser component is installed.', { version: installedTag })
    return `${base} · ${note}`
  }
  if (result && !result.updateAvailable) {
    const base = t('Up to date · {version}', { version: result.currentTag })
    return result.browserInstalledInImage
      ? base
      : `${base} · ${t('No Browser component in the current VM runtime.')}`
  }
  if (result && !result.browserInstalledInImage) {
    return `${t('Checks GitHub Releases directly from this computer.')} ${t('No Browser component in the current VM runtime.')}`
  }
  return t('Checks GitHub Releases directly from this computer.')
}
