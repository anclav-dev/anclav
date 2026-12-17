/* Settings → General → About: guest system image update row, styled identically
   to `VersionRow` and backed by the shared `image-update-store` so sidebar and
   Settings progress stay synchronized. */
import { DownloadIcon, HardDriveIcon } from 'lucide-react'

import { errorMessage, type ImageOffer } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useImageUpdate, type ImageCheckedResult, type ImageUpdateState } from '~/shared/image-update-store'

import { Button, InlineButton } from '~/shared/ui/button'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

function updatePercent(done: number, total: number): number {
  return total <= 0 ? 0 : Math.max(0, Math.min(100, Math.round((done / total) * 100)))
}

function systemImageStatus({
  state,
  checkedResult,
  currentImageId,
  onCancel,
}: {
  state: ImageUpdateState
  checkedResult: ImageCheckedResult | null
  currentImageId?: string | null
  onCancel: () => void
}) {
  if (state.phase === 'downloading') {
    if (state.step === 'check' || state.step === 'import') {
      const label = state.step === 'check' ? t('Verifying image…') : t('Installing image…')
      return (
        <span className="inline-flex items-center gap-1.5">
          <Spinner size="xs" />
          <span>{label}</span>
        </span>
      )
    }
    const pct = updatePercent(state.done, state.total)
    return (
      <div className="flex flex-col gap-1.5 pt-1">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>{t('Downloading image')} · {pct}%</span>
          <InlineButton onClick={onCancel}>{t('Cancel')}</InlineButton>
        </div>
        <div
          role="progressbar"
          aria-label={t('Downloading image')}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
          className="h-1 w-full max-w-64 overflow-hidden rounded-xs bg-border"
        >
          <div
            className="h-full bg-foreground transition-[width] duration-150 ease-out motion-reduce:transition-none"
            style={{ width: `${pct}%` }}
          />
        </div>
      </div>
    )
  }
  const failure = state.phase === 'failed' ? state.error : (checkedResult?.error ?? null)
  if (failure !== null) {
    return <span role="alert" className="text-destructive-foreground">{errorMessage(failure)}</span>
  }
  if (state.phase === 'available' || state.phase === 'cancelled') {
    return (
      <span>
        {state.bytes
          ? t('New system image ready ({size}). Restart profiles after downloading to apply.', { size: sizeText(state.bytes) })
          : t('New system image ready. Restart profiles after downloading to apply.')}
      </span>
    )
  }
  if (checkedResult?.upToDate) {
    return <span>{t('System image is up to date')}</span>
  }
  if ((checkedResult !== null && checkedResult.current === null) || (checkedResult === null && currentImageId === null)) {
    return <span className="text-muted-foreground">{t('Not installed locally')}</span>
  }
  return undefined
}

/** Manual & startup-synced guest system image update row in Settings → General → About. */
export function SystemImageUpdateRow({
  currentImageId,
  checkOffer,
}: {
  /** Installed guest image id from `AppSettings.image`, or `null` when none is installed. */
  currentImageId?: string | null
  /** Override for deterministic unit tests; defaults to `api.imageOffer`. */
  checkOffer?: () => Promise<ImageOffer>
}) {
  const { state, checking, checkedResult, checkNow, startDownload, cancelDownload } = useImageUpdate()
  const shownId = checkedResult?.current ?? currentImageId ?? null
  const busy = checking || state.phase === 'downloading'
  const canDownload = state.phase === 'available' || state.phase === 'failed' || state.phase === 'cancelled'

  return (
    <SettingsRow
      title={t('System image')}
      icon={<HardDriveIcon />}
      status={systemImageStatus({
        state,
        checkedResult,
        currentImageId,
        onCancel: () => { void cancelDownload() },
      })}
      control={(
        <div className="flex flex-wrap items-center gap-2">
          {shownId ? (
            <Hint text={t('The system every machine starts from')}>
              <span className="font-mono text-xs text-muted-foreground">{shownId}</span>
            </Hint>
          ) : null}
          {canDownload ? (
            <Hint wrap text={t('Download the new system; restart a profile to use it')}>
              <Button size="xs" disabled={busy} onClick={() => { void startDownload() }}>
                <DownloadIcon aria-hidden />
                {t('Download update')}
              </Button>
            </Hint>
          ) : (
            <Button
              size="xs"
              variant="ghost"
              disabled={busy}
              onClick={() => { void checkNow(checkOffer ? { offerFn: checkOffer } : undefined) }}
            >
              {checking ? <Spinner /> : null}
              {t('Check for updates')}
            </Button>
          )}
        </div>
      )}
    />
  )
}
