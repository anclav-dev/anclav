/* Settings → Guest image: «Check for updates» asks the address what is
   published (ADR 0027); a newer image downloads here with its progress and
   «Cancel», straight from this computer. One row; the section's other rows
   (the image, old images, «Import…») stay as they are. */
import { useEffect, useState } from 'react'
import { CloudDownloadIcon } from 'lucide-react'

import { api, CoreError, errorMessage, type LocalImage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'

import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Progress } from '~/shared/ui/progress'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

import { DIRECT_LINE, downloadLine } from './image-words'
import { useImageDownload, type ImageDownloadState } from './use-image-download'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

type LocalImportProps = {
  hasImage?: boolean
  localImage?: LocalImage | null
  installingLocal?: boolean
  onInstallLocal?: () => void
}

export function ImageUpdateRow({
  onInstalled,
  download,
  hasImage = true,
  localImage,
  installingLocal = false,
  onInstallLocal,
}: LocalImportProps & {
  onInstalled: () => void
  /** Shared download state lifted by the parent section to avoid duplicate listeners. */
  download?: ImageDownloadState
}) {
  const [foundLocal, setFoundLocal] = useState<LocalImage | null>(null)
  const [busyLocal, setBusyLocal] = useState(false)
  const shouldProbe = !hasImage && localImage === undefined

  useEffect(() => {
    if (!shouldProbe) return
    let cancelled = false
    api.findLocalImage().then(found => { if (!cancelled) setFoundLocal(found) }, () => {})
    return () => { cancelled = true }
  }, [shouldProbe])

  const effectiveLocal = !hasImage ? (localImage !== undefined ? localImage : foundLocal) : null
  const handleInstallLocal = onInstallLocal ?? (() => {
    if (!effectiveLocal || busyLocal) return
    setBusyLocal(true)
    api.importImageFrom(effectiveLocal.path)
      .then(() => { showToast(t('VM runtime imported'), 'success'); onInstalled() }, showError)
      .finally(() => setBusyLocal(false))
  })
  const localProps = {
    localImage: effectiveLocal,
    installingLocal: onInstallLocal ? installingLocal : busyLocal,
    onInstallLocal: handleInstallLocal,
  }

  if (download) return <ImageUpdateRowView d={download} {...localProps} />
  return <ManagedImageUpdateRow onInstalled={onInstalled} {...localProps} />
}

function ManagedImageUpdateRow({ onInstalled, localImage, installingLocal, onInstallLocal }: {
  onInstalled: () => void
  localImage: LocalImage | null
  installingLocal: boolean
  onInstallLocal: () => void
}) {
  const d = useImageDownload(false, onInstalled)
  return <ImageUpdateRowView d={d} localImage={localImage} installingLocal={installingLocal} onInstallLocal={onInstallLocal} />
}

function ImageUpdateRowView({ d, localImage, installingLocal, onInstallLocal }: {
  d: ImageDownloadState
  localImage: LocalImage | null
  installingLocal: boolean
  onInstallLocal: () => void
}) {
  const running = d.download?.state === 'running' ? d.download : null
  if (running) {
    const known = running.step === 'download' && running.total > 0 ? running.done / running.total : null
    return (
      <SettingsRow title={t('Updates')} icon={<CloudDownloadIcon />}
        description={<span className="flex flex-col gap-1.5">
          {downloadLine(running)}
          <Progress value={known} label={t('VM runtime download')} />
          {DIRECT_LINE()}
        </span>}
        control={running.step === 'download'
          ? <Button size="xs" variant="outline" onClick={d.cancel}>{t('Cancel')}</Button>
          : null} />
    )
  }
  const offer = d.offer
  const available = offer?.state === 'available' && offer.bytes !== null ? offer.bytes : null
  const localButton = localImage ? (
    <Hint wrap text={t('Use the system already found on this computer; nothing to download')}>
      <Button size="xs" variant={available !== null ? 'outline' : 'default'} disabled={installingLocal}
        onClick={onInstallLocal}>
        {installingLocal ? <Spinner /> : null}
        {t('Install local runtime')}
      </Button>
    </Hint>
  ) : null
  return (
    <SettingsRow title={t('Updates')} icon={<CloudDownloadIcon />}
      description={describe(d, localImage)}
      control={
        <div className="flex items-center gap-2">
          {localButton}
          {available !== null
            ? <Button size="xs" disabled={installingLocal} onClick={d.start}>{t('Download {size}', { size: sizeText(available) })}</Button>
            : <Button size="xs" variant="ghost" disabled={d.asking || installingLocal} onClick={d.ask}>
                {d.asking ? <Spinner /> : null}
                {t('Check for updates')}
              </Button>}
        </div>
      } />
  )
}

function describe(d: ReturnType<typeof useImageDownload>, localImage: LocalImage | null): string {
  if (d.failure) return errorMessage(d.failure)
  if (d.download?.state === 'failed') return new CoreError(d.download.error).message
  if (d.download?.state === 'cancelled') return t('The download was stopped; what arrived is kept for the next try.')
  switch (d.offer?.state) {
    case 'available': return t('A newer VM runtime is published. {direct}', { direct: DIRECT_LINE() })
    case 'upToDate': return t('The VM runtime is up to date.')
    case 'notPublished':
      return localImage
        ? t('A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.', { path: localImage.displayPath })
        : desktopPlatform() === 'windows'
          ? t('No VM runtime is published yet. Import an existing runtime folder.')
          : t('No VM runtime is published yet: build it yourself and import it.')
    case 'otherVersion': return t('The published VM runtime is for another version of anclav: update the app.')
    default:
      return localImage
        ? t('A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.', { path: localImage.displayPath })
        : t('Newer VM runtimes are downloaded from this computer and checked before use.')
  }
}
