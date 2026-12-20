/* Step 1 (Environment) and the 3-step indicator for first-run onboarding
   (`app/OnboardingScreen.tsx`). Step 2 lives in `app/OnboardingLookStep.tsx`
   and Step 3 in `app/OnboardingReadyStep.tsx`. */
import { CheckIcon, LaptopIcon, ServerIcon } from 'lucide-react'

import type { ImageDownloadState } from '~/features/image'
import type { ImageDownload, LocalImage } from '~/shared/api'
import { sizeText } from '~/shared/format'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { ChoiceCard } from '~/shared/ui/choice-card'
import { Dot } from '~/shared/ui/dot'
import { Spinner } from '~/shared/ui/spinner'

import type { OnboardingMode, OnboardingStep } from './image-gate-session'

function runningLabel(download: Extract<ImageDownload, { state: 'running' }>): string {
  const pct = download.step === 'download' && download.total > 0
    ? Math.round(Math.min(1, Math.max(0, download.done / download.total)) * 100)
    : null
  if (pct !== null) return t('Downloading VM runtime… {pct}%', { pct })
  switch (download.step) {
    case 'download': return t('Downloading…')
    case 'check': return t('Verifying…')
    case 'import': return t('Installing…')
  }
}

export function OnboardingStepNav({ step, onSelectStep }: {
  step: OnboardingStep
  onSelectStep: (target: OnboardingStep) => void
}) {
  const items: readonly { num: OnboardingStep; label: string }[] = [
    { num: 1, label: t('Environment') },
    { num: 2, label: t('Look & feel') },
    { num: 3, label: t('Ready') },
  ]
  return (
    <nav aria-label={t('Setup steps')} className="mt-5 flex flex-wrap items-center gap-1.5">
      {items.map(item => {
        if (item.num < step) {
          return (
            <Button key={item.num} size="xs" variant="ghost-muted" onClick={() => onSelectStep(item.num)}>
              <CheckIcon aria-hidden className="size-3.5" />
              <span>{item.num}. {item.label}</span>
            </Button>
          )
        }
        if (item.num === step) {
          return (
            <span
              key={item.num}
              aria-current="step"
              className="inline-flex h-6 items-center gap-1.5 rounded-sm border border-foreground/32 bg-field px-2 text-xs font-medium text-foreground"
            >
              <span>{item.num}. {item.label}</span>
            </span>
          )
        }
        return (
          <span key={item.num} className="inline-flex h-6 items-center gap-1.5 rounded-sm px-2 text-xs text-muted-foreground/60">
            <span>{item.num}. {item.label}</span>
          </span>
        )
      })}
    </nav>
  )
}

function LocalImageStatusLine({ state, ready, localImage, importing }: {
  state: ImageDownloadState
  ready: boolean
  localImage: LocalImage | null
  importing: boolean
}) {
  if (ready) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-foreground">
        <Dot tone="ok" />
        {t('Ready')}
      </span>
    )
  }
  if (state.download?.state === 'running') {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
        <Spinner size="xs" aria-hidden />
        {runningLabel(state.download)}
      </span>
    )
  }
  if (importing) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        <Spinner size="xs" aria-hidden />
        {t('Installing VM runtime…')}
      </span>
    )
  }
  if (state.offer?.state === 'available' && state.offer.bytes !== null) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
        <Dot tone="off" />
        {t('VM runtime · {size}', { size: sizeText(state.offer.bytes) })}
      </span>
    )
  }
  if (localImage) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-foreground">
        <Dot tone="ok" />
        {t('Local VM runtime ready')}
      </span>
    )
  }
  if (state.asking) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        <Spinner size="xs" aria-hidden />
        {t('Checking…')}
      </span>
    )
  }
  if (state.failure) {
    return (
      <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-destructive-foreground">
        <Dot tone="broken" />
        {t('Unavailable')}
      </span>
    )
  }
  return (
    <span className="mt-2 inline-flex items-center gap-1.5 text-xs text-muted-foreground">
      <Dot tone="attention" />
      {t('Manual import')}
    </span>
  )
}

export function EnvironmentStep({
  mode, onModeChange, downloadState, isReady, localImage, importing, importError, onImport, onPrimary, onSkip,
}: {
  mode: OnboardingMode
  onModeChange: (next: OnboardingMode) => void
  downloadState: ImageDownloadState
  isReady: boolean
  localImage: LocalImage | null
  importing: boolean
  importError: string | null
  onImport: () => void
  onPrimary: () => void
  onSkip: () => void
}) {
  const running = downloadState.download?.state === 'running'
  const available = !running && !downloadState.asking && !downloadState.failure
    && downloadState.offer?.state === 'available' && downloadState.offer.bytes !== null
  const primaryLabel = mode === 'local' && !isReady && !running && !importing
    ? (available ? t('Download & continue') : localImage ? t('Install local & continue') : t('Continue'))
    : t('Continue')

  return (
    <section className="mt-6">
      <h1 className="text-2xl font-medium tracking-tight text-foreground">
        {t('Where will your profiles run?')}
      </h1>
      <p className="mt-1.5 text-sm text-muted-foreground">
        {t('Choose your default setup. You can use both local machines and remote servers anytime.')}
      </p>

      <div role="radiogroup" aria-label={t('Where will your profiles run?')} className="mt-5 grid gap-3">
        <ChoiceCard
          role="radio"
          aria-checked={mode === 'local'}
          chosen={mode === 'local'}
          className={cn('w-full rounded-xl p-4', mode === 'local' ? 'bg-field' : 'bg-background')}
          onClick={() => onModeChange('local')}
        >
          <div className="flex w-full items-center justify-between gap-2">
            <span className="flex items-center gap-2 text-sm font-medium text-foreground">
              <LaptopIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
              <span>{t('This computer')}</span>
              <Badge variant="secondary" size="sm">{t('Default')}</Badge>
            </span>
            {mode === 'local' ? <CheckIcon aria-hidden className="size-4 shrink-0 text-foreground" /> : null}
          </div>
          <span className="mt-1 text-xs text-muted-foreground">
            {t('Isolated Linux VMs on this machine.')}
          </span>
          <LocalImageStatusLine state={downloadState} ready={isReady} localImage={localImage} importing={importing} />
        </ChoiceCard>

        <ChoiceCard
          role="radio"
          aria-checked={mode === 'server'}
          chosen={mode === 'server'}
          className={cn('w-full rounded-xl p-4', mode === 'server' ? 'bg-field' : 'bg-background')}
          onClick={() => onModeChange('server')}
        >
          <div className="flex w-full items-center justify-between gap-2">
            <span className="flex items-center gap-2 text-sm font-medium text-foreground">
              <ServerIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
              <span>{t('Remote server (VPS)')}</span>
            </span>
            {mode === 'server' ? <CheckIcon aria-hidden className="size-4 shrink-0 text-foreground" /> : null}
          </div>
          <span className="mt-1 text-xs text-muted-foreground">
            {t('Lightweight mode — skip downloading the local VM runtime and run profiles on your own Linux servers.')}
          </span>
          <span className="mt-1.5 text-2xs text-muted-foreground">
            {t('You can install the local VM runtime anytime later in Settings → Machines.')}
          </span>
        </ChoiceCard>
      </div>

      {mode === 'local' && !isReady && !running ? (
        <div className="mt-2.5 flex flex-wrap items-center gap-2">
          <Button variant="ghost-muted" size="xs" disabled={importing} onClick={onImport}>
            {importing ? <Spinner size="xs" /> : null}
            {t('Import image…')}
          </Button>
          {importError ? (
            <p role="alert" className="select-text text-xs text-destructive-foreground">{importError}</p>
          ) : null}
        </div>
      ) : null}

      <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
        <InlineButton
          tone="quiet"
          className="text-2xs text-muted-foreground/60 hover:text-muted-foreground"
          onClick={onSkip}
        >
          {t('Skip setup')}
        </InlineButton>
        <Button size="lg" onClick={onPrimary}>{primaryLabel}</Button>
      </div>
    </section>
  )
}
