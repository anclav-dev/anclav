/* Changelog dialog for an upstream Camoufox browser release: renders untrusted
   remote text through `VisibleText`, shows live download progress or errors,
   and lets the person start 1-click download & install right from the footer. */
import { Fragment } from 'react'

import { CoreError, errorMessage, type BrowserUpdateCheck } from '~/shared/api'
import { t } from '~/shared/i18n'
import { bytesWord } from '~/shared/profile-words'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Progress } from '~/shared/ui/progress'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { DIRECT_LINE, downloadLine, useImageDownload, type ImageDownloadState } from '~/features/image'
import {
  browserDownloadError,
  browserDownloadLine,
  type BrowserUpdateDownloadState,
} from './use-browser-update'

export function ManagedBrowserChangelogDialog({
  open,
  release,
  browserDownload,
  onClose,
  onImageInstalled,
}: {
  open: boolean
  release: BrowserUpdateCheck
  browserDownload: BrowserUpdateDownloadState
  onClose: () => void
  onImageInstalled: () => void
}) {
  const image = useImageDownload(false, onImageInstalled)
  return (
    <BrowserChangelogDialogView
      open={open}
      release={release}
      image={image}
      browserDownload={browserDownload}
      onClose={onClose}
    />
  )
}

export function BrowserChangelogDialogView({
  open,
  release,
  image,
  browserDownload,
  onClose,
}: {
  open: boolean
  release: BrowserUpdateCheck
  image: ImageDownloadState
  browserDownload: BrowserUpdateDownloadState
  onClose: () => void
}) {
  const doneBrowser = browserDownload.progress?.state === 'done' ? browserDownload.progress : null
  const installedVersion = doneBrowser?.tag
    ?? (!release.updateAvailable && release.overrideInstalled ? release.currentTag : null)
  const publishedDate = release.publishedAt ? release.publishedAt.slice(0, 10) : null

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>
            {release.releaseName
              ? <VisibleText text={release.releaseName} />
              : <>{t('Isolated Browser')} <VisibleText text={release.latestTag} /></>}
          </DialogTitle>
          <DialogDescription className="flex flex-wrap items-center gap-2">
            {installedVersion ? (
              <Badge variant="success" size="sm">
                {t('Up to date · {version}', { version: installedVersion })}
              </Badge>
            ) : (
              <span className="font-mono text-xs">
                {t('Current {current}', { current: release.currentTag })} → {t('Latest')} <VisibleText text={release.latestTag} />
              </span>
            )}
            {release.prerelease ? <Badge variant="secondary" size="sm">{t('Pre-release')}</Badge> : null}
            {publishedDate ? (
              <span className="text-2xs text-muted-foreground">
                {t('Published {date}', { date: publishedDate })}
              </span>
            ) : null}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="rounded-md border border-border/60 bg-card p-3 font-sans text-xs whitespace-pre-wrap wrap-anywhere text-foreground">
            {release.releaseNotes
              ? <ReleaseNotesLines text={release.releaseNotes} />
              : t('No release notes provided.')}
          </div>
          {!installedVersion && !release.hasArm64Asset ? (
            <p className="text-xs text-warning-foreground">
              {t('A Linux arm64 asset is not attached to this release yet.')}
            </p>
          ) : null}
          <ChangelogStatus
            release={release}
            image={image}
            browserDownload={browserDownload}
            installedVersion={installedVersion}
          />
        </DialogPanel>
        <ChangelogFooter
          release={release}
          image={image}
          browserDownload={browserDownload}
          installedVersion={installedVersion}
          onClose={onClose}
        />
      </DialogPopup>
    </Dialog>
  )
}

function ChangelogStatus({
  release,
  image,
  browserDownload,
  installedVersion,
}: {
  release: BrowserUpdateCheck
  image: ImageDownloadState
  browserDownload: BrowserUpdateDownloadState
  installedVersion: string | null
}) {
  if (installedVersion) {
    return (
      <p className="text-xs text-success-foreground">
        {release.browserInstalledInImage
          ? t('Isolated Browser {version} is installed and will be used the next time a machine starts.', { version: installedVersion })
          : t('Isolated Browser {version} is downloaded and will be used once a VM runtime with the Browser component is installed.', { version: installedVersion })}
      </p>
    )
  }
  const runningBrowser = browserDownload.progress?.state === 'running' ? browserDownload.progress : null
  const browserErr = browserDownloadError(browserDownload.progress, browserDownload.startError)
  if (runningBrowser) {
    return (
      <div className="flex flex-col gap-1.5 text-xs text-muted-foreground">
        <span>{browserDownloadLine(runningBrowser)}</span>
        <Progress
          value={runningBrowser.total > 0 && runningBrowser.done < runningBrowser.total
            ? runningBrowser.done / runningBrowser.total
            : null}
          label={t('Isolated Browser download')}
        />
        <span>{t('Downloads directly from GitHub Releases on this computer, not through a profile’s exit.')}</span>
      </div>
    )
  }
  if (browserErr) {
    return <p className="text-xs text-destructive-foreground">{browserErr}</p>
  }
  if (release.hasArm64Asset) {
    return (
      <p className="text-xs text-muted-foreground">
        {t('Downloads directly from GitHub Releases on this computer, not through a profile’s exit.')}
      </p>
    )
  }
  const runningImage = image.download?.state === 'running' ? image.download : null
  if (runningImage) {
    return (
      <div className="flex flex-col gap-1.5 text-xs text-muted-foreground">
        <span>{downloadLine(runningImage)}</span>
        <Progress
          value={runningImage.step === 'download' && runningImage.total > 0 ? runningImage.done / runningImage.total : null}
          label={t('VM runtime download')}
        />
        <span>{DIRECT_LINE()}</span>
      </div>
    )
  }
  return <p className="text-xs text-muted-foreground">{describeImageStatus(image)}</p>
}

function ChangelogFooter({
  release,
  image,
  browserDownload,
  installedVersion,
  onClose,
}: {
  release: BrowserUpdateCheck
  image: ImageDownloadState
  browserDownload: BrowserUpdateDownloadState
  installedVersion: string | null
  onClose: () => void
}) {
  if (installedVersion) {
    return (
      <DialogFooter>
        <Button size="sm" onClick={onClose}>{t('Close')}</Button>
      </DialogFooter>
    )
  }
  const runningBrowser = browserDownload.progress?.state === 'running' ? browserDownload.progress : null
  const browserErr = browserDownloadError(browserDownload.progress, browserDownload.startError)
  const runningImage = image.download?.state === 'running' ? image.download : null
  const availableBytes = image.offer?.state === 'available' && image.offer.bytes !== null ? image.offer.bytes : null
  return (
    <DialogFooter>
      <Button size="sm" variant="ghost" onClick={onClose}>{t('Close')}</Button>
      {runningBrowser ? (
        <Button size="sm" variant="outline" onClick={browserDownload.cancel}>{t('Cancel')}</Button>
      ) : release.hasArm64Asset ? (
        <Button size="sm" disabled={browserDownload.starting} onClick={browserDownload.start}>
          {browserDownload.starting ? <Spinner /> : null}
          {browserErr ? t('Retry') : t('Download & install')}
        </Button>
      ) : runningImage ? (
        runningImage.step === 'download' ? (
          <Button size="sm" variant="outline" onClick={image.cancel}>{t('Cancel')}</Button>
        ) : null
      ) : availableBytes !== null ? (
        <Button size="sm" onClick={image.start}>
          {t('Download {size}', { size: bytesWord(availableBytes) })}
        </Button>
      ) : (
        <Button size="sm" variant="outline" disabled={image.asking} onClick={image.ask}>
          {image.asking ? <Spinner /> : null}
          {t('Check image update')}
        </Button>
      )}
    </DialogFooter>
  )
}

/** Renders untrusted multi-line release notes line-by-line through `VisibleText`. */
function ReleaseNotesLines({ text }: { text: string }) {
  const lines = text.split(/\r?\n/)
  return lines.map((line, i) => (
    <Fragment key={i}>
      {i > 0 ? '\n' : null}
      <VisibleText text={line} />
    </Fragment>
  ))
}

function describeImageStatus(image: ImageDownloadState): string {
  if (image.failure) return errorMessage(image.failure)
  if (image.download?.state === 'failed') return new CoreError(image.download.error).message
  if (image.download?.state === 'cancelled') return t('The download was stopped; what arrived is kept for the next try.')
  switch (image.offer?.state) {
    case 'available': return t('A newer VM runtime is published. {direct}', { direct: DIRECT_LINE() })
    case 'upToDate':
    case 'notPublished':
      return t('No newer signed VM runtime is published yet. Build or import an updated runtime when ready.')
    case 'otherVersion':
      return t('The published VM runtime is for another version of anclav: update the app.')
    default:
      return t('Browser updates are delivered inside signed VM runtimes. Checks GitHub Releases directly from this computer.')
  }
}
