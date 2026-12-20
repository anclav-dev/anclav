/* Step 3 (Ready + strictly opt-in anonymous statistics) for first-run
   onboarding (`app/OnboardingScreen.tsx`). */
import { useId } from 'react'
import { KeyRoundIcon, ServerIcon, ShieldCheckIcon } from 'lucide-react'

import type { ImageDownloadState } from '~/features/image'
import type { LocalImage, TelemetryView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button, InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { Dot } from '~/shared/ui/dot'
import { Panel } from '~/shared/ui/panel'
import { Spinner } from '~/shared/ui/spinner'

import type { OnboardingMode } from './image-gate-session'
import { GuestImageRow } from './SetupChecklistRows'

function ReadyImageActions({
  downloadState, isReady, ended, localImage, importing, onStartDownload, onRetryOffer, onInstallLocal, onImport,
}: {
  downloadState: ImageDownloadState
  isReady: boolean
  ended: string | null
  localImage: LocalImage | null
  importing: boolean
  onStartDownload: () => void
  onRetryOffer: () => void
  onInstallLocal: () => void
  onImport: () => void
}) {
  if (isReady) return null
  const running = downloadState.download?.state === 'running' ? downloadState.download : null
  if (running) {
    if (running.step !== 'download') return null
    return (
      <div className="flex flex-wrap items-center gap-2 px-5 py-3">
        <Button size="xs" variant="outline" onClick={downloadState.cancel}>{t('Cancel')}</Button>
      </div>
    )
  }
  const available = !downloadState.asking && !downloadState.failure
    && downloadState.offer?.state === 'available' && downloadState.offer.bytes !== null

  return (
    <div className="flex flex-wrap items-center gap-2 px-5 py-3">
      {downloadState.failure ? (
        <Button size="xs" variant="outline" disabled={importing} onClick={onRetryOffer}>{t('Retry')}</Button>
      ) : available ? (
        <Button size="xs" variant="outline" disabled={importing} onClick={onStartDownload}>
          {ended ? t('Download again') : t('Download VM runtime')}
        </Button>
      ) : localImage ? (
        <Button size="xs" variant="outline" disabled={importing} onClick={onInstallLocal}>
          {importing ? <Spinner size="xs" /> : null}
          {t('Install local runtime')}
        </Button>
      ) : null}
      <Button size="xs" variant="outline" disabled={importing} onClick={onImport}>
        {importing ? <Spinner size="xs" /> : null}
        {t('Import folder…')}
      </Button>
    </div>
  )
}

function TelemetryOptInCard({ checked, onChange, onPreview }: {
  checked: boolean
  onChange: (next: boolean) => void
  onPreview: () => void
}) {
  const checkboxId = useId()
  return (
    <div className="mt-5 rounded-xl border border-input bg-field p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-3">
          <Checkbox
            id={checkboxId}
            variant="contrast"
            aria-label={t('Help improve anclav')}
            checked={checked}
            onCheckedChange={v => onChange(Boolean(v))}
            className="mt-0.5"
          />
          <label htmlFor={checkboxId} className="flex min-w-0 flex-1 cursor-pointer flex-col gap-1">
            <span className="text-sm font-medium text-foreground">{t('Help improve anclav')}</span>
            <span className="text-xs leading-relaxed text-muted-foreground">
              {t('Send one anonymous daily check-in with OS, app version, and profile counts. Never collects IPs, paths, keys, or names.')}
            </span>
            {checked ? (
              <span className="text-2xs text-foreground">
                {t('Thanks — helps prioritize fixes for your OS.')}
              </span>
            ) : null}
          </label>
        </div>
        <InlineButton
          tone="muted"
          className="shrink-0 text-xs"
          onClick={e => {
            e.stopPropagation()
            onPreview()
          }}
        >
          {t('Preview JSON')}
        </InlineButton>
      </div>
    </div>
  )
}

function OnboardingGuaranteeFooter() {
  return (
    <footer className="mt-6 flex flex-col gap-2 border-t border-border/60 pt-4 text-xs text-muted-foreground">
      <div className="flex items-start gap-2">
        <KeyRoundIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <span>
          {desktopPlatform() === 'windows'
            ? t('Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.')
            : desktopPlatform() === 'linux'
              ? t('Your Secret Store is encrypted locally with one master key in Secret Service — switch to 1Password or Bitwarden anytime in Settings.')
              : t('Your Secret Store is encrypted locally with one master key in macOS Keychain — switch to 1Password or Bitwarden anytime in Settings.')}
        </span>
      </div>
      <div className="flex items-start gap-2">
        <ShieldCheckIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <span>{t("No administrator password required · This computer's network settings are never modified.")}</span>
      </div>
    </footer>
  )
}

export function ReadyStep({
  mode, downloadState, isReady, ended, noProfiles, localImage, importing, importError,
  telemetryView, telemetryOptIn, onTelemetryOptInChange, onPreviewJson,
  onStartDownload, onRetryOffer, onInstallLocal, onImport, onBack, onFinish,
}: {
  mode: OnboardingMode
  downloadState: ImageDownloadState
  isReady: boolean
  ended: string | null
  noProfiles: boolean
  localImage: LocalImage | null
  importing: boolean
  importError: string | null
  telemetryView: TelemetryView | null
  telemetryOptIn: boolean
  onTelemetryOptInChange: (next: boolean) => void
  onPreviewJson: () => void
  onStartDownload: () => void
  onRetryOffer: () => void
  onInstallLocal: () => void
  onImport: () => void
  onBack: () => void
  onFinish: () => void
}) {
  const ctaLabel = mode === 'server'
    ? t('Connect a server')
    : isReady && noProfiles
      ? t('Create first profile')
      : t('Open anclav')

  return (
    <section className="mt-6">
      <h1 className="text-2xl font-medium tracking-tight text-foreground">{t('You are all set')}</h1>
      <p className="mt-1.5 text-sm text-muted-foreground">
        {mode === 'server'
          ? t('Connect your first Linux server to run profiles remotely.')
          : t('Start your first isolated machine right away — or adjust defaults in Settings anytime.')}
      </p>

      <Panel flush className="mt-5">
        {mode === 'local' ? (
          <div className="stage-panel-divided">
            <GuestImageRow
              state={downloadState}
              ready={isReady}
              ended={ended}
              importError={importError}
              localImage={localImage}
            />
            <ReadyImageActions
              downloadState={downloadState}
              isReady={isReady}
              ended={ended}
              localImage={localImage}
              importing={importing}
              onStartDownload={onStartDownload}
              onRetryOffer={onRetryOffer}
              onInstallLocal={onInstallLocal}
              onImport={onImport}
            />
          </div>
        ) : (
          <div className="flex items-start gap-3 px-5 py-4">
            <ServerIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-sm font-medium text-foreground">{t('Remote server mode')}</span>
                <span className="inline-flex items-center gap-1.5 text-xs text-foreground">
                  <Dot tone="ok" />
                  {t('Ready')}
                </span>
              </div>
              <p className="mt-1 text-xs text-muted-foreground">
                {t('Clicking «Connect a server» opens Settings → Servers. You can install the local VM runtime anytime later in Settings → Machines.')}
              </p>
            </div>
          </div>
        )}
      </Panel>

      {telemetryView !== null && !telemetryView.envDisabled ? (
        <TelemetryOptInCard checked={telemetryOptIn} onChange={onTelemetryOptInChange} onPreview={onPreviewJson} />
      ) : null}

      <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
        <Button variant="ghost" size="lg" onClick={onBack}>{t('Back')}</Button>
        <Button size="lg" onClick={onFinish}>{ctaLabel}</Button>
      </div>

      <OnboardingGuaranteeFooter />
    </section>
  )
}
