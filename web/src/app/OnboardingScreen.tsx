/* Fullscreen 3-step first-run onboarding (`ImageGate`):
   1. Environment (This computer vs Remote server, optional background VM download)
   2. Look & feel (live colour preset, interface size, menu bar icon, auto-stop idle)
   3. Ready + strictly opt-in anonymous statistics with live JSON preview.
   Language changes preserve `{ step, mode }` across the reload via `sessionStorage`. */
import { GlobeIcon } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'

import { useImageDownload } from '~/features/image'
import {
  api, CoreError, errorMessage, type AppSettings, type ImageDownload, type LocalImage, type TelemetryView,
} from '~/shared/api'
import { saveAppearance } from '~/shared/appearance'
import { LANGS, lang, setLang, t, type Lang } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { publishTelemetryState, subscribeTelemetryState } from '~/shared/telemetry-store'
import { useAppearance } from '~/shared/useAppearance'
import { showError } from '~/shared/ui/error-toast'
import { OptionSelect } from '~/shared/ui/option-select'
import { TelemetryPreviewDialog } from '~/shared/ui/TelemetryPreviewDialog'
import { Wordmark } from '~/shared/ui/wordmark'

import {
  clearOnboardingDraft, markImageGateDismissed, markOnboardingDone, readOnboardingDraft, writeOnboardingDraft,
  type OnboardingMode, type OnboardingStep,
} from './image-gate-session'
import { LookAndFeelStep } from './OnboardingLookStep'
import { ReadyStep } from './OnboardingReadyStep'
import { EnvironmentStep, OnboardingStepNav } from './OnboardingSteps'

function endedLine(download: ImageDownload | null): string | null {
  if (download?.state === 'failed') return new CoreError(download.error).message
  if (download?.state === 'cancelled') return t('The download was stopped; what arrived is kept for the next try.')
  return null
}

function useOnboardingImage(initialSettings?: AppSettings | null) {
  const [ready, setReady] = useState(false)
  const markReady = useCallback(() => setReady(true), [])
  const d = useImageDownload(true, markReady)
  const [localImage, setLocalImage] = useState<LocalImage | null>(null)
  const [importing, setImporting] = useState(false)
  const [importError, setImportError] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    api.findLocalImage().then(found => { if (active) setLocalImage(found) }, () => {})
    return () => { active = false }
  }, [])

  const isReady = ready
    || (initialSettings?.image !== null && initialSettings?.image !== undefined)
    || d.offer?.state === 'upToDate'
    || d.download?.state === 'done'
    || d.download?.state === 'upToDate'
  const running = d.download?.state === 'running'
  const available = !running && !d.asking && !d.failure
    && d.offer?.state === 'available' && d.offer.bytes !== null

  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const installLocal = () => {
    if (!localImage || importing) return
    setImporting(true)
    setImportError(null)
    api.importImageFrom(localImage.path)
      .then(
        () => { if (mountedRef.current) setReady(true) },
        (err: unknown) => { if (mountedRef.current) setImportError(errorMessage(err)) },
      )
      .finally(() => { if (mountedRef.current) setImporting(false) })
  }

  const importImage = () => {
    if (importing) return
    setImporting(true)
    setImportError(null)
    api.importImage()
      .then(
        next => { if (mountedRef.current && next) setReady(true) },
        (err: unknown) => { if (mountedRef.current) setImportError(errorMessage(err)) },
      )
      .finally(() => { if (mountedRef.current) setImporting(false) })
  }

  const startDownload = () => { setImportError(null); d.start() }
  const retryOffer = () => { setImportError(null); d.ask() }

  return {
    d, localImage, importing, importError, isReady, running, available,
    installLocal, importImage, startDownload, retryOffer,
  }
}

function useOnboardingBehavior(initialSettings?: AppSettings | null) {
  const [settings, setSettings] = useState<AppSettings | null>(initialSettings ?? null)
  const [loading, setLoading] = useState(!initialSettings)
  const [menuBarBusy, setMenuBarBusy] = useState(false)
  const [idleBusy, setIdleBusy] = useState(false)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => {
    if (initialSettings) return
    let active = true
    api.appSettings()
      .then(next => { if (active) setSettings(next) }, () => {})
      .finally(() => { if (active) setLoading(false) })
    return () => { active = false }
  }, [initialSettings])

  const toggleMenuBar = (next: boolean) => {
    if (menuBarBusy || !settings) return
    const prevValue = settings.menuBarIcon
    setMenuBarBusy(true)
    setSettings(cur => (cur ? { ...cur, menuBarIcon: next } : cur))
    api.setMenuBarIcon(next)
      .then(
        updated => { if (mountedRef.current) setSettings(cur => (cur ? { ...cur, menuBarIcon: updated.menuBarIcon } : updated)) },
        (e: unknown) => {
          if (mountedRef.current) setSettings(cur => (cur ? { ...cur, menuBarIcon: prevValue } : cur))
          showError(e)
        },
      )
      .finally(() => { if (mountedRef.current) setMenuBarBusy(false) })
  }

  const toggleIdleStop = (next: boolean) => {
    if (idleBusy || !settings) return
    const prevIdle = settings.idle
    const nextIdle = { ...prevIdle, stop: next }
    setIdleBusy(true)
    setSettings(cur => (cur ? { ...cur, idle: nextIdle } : cur))
    api.setIdle(nextIdle)
      .then(
        updated => { if (mountedRef.current) setSettings(cur => (cur ? { ...cur, idle: updated.idle } : updated)) },
        (e: unknown) => {
          if (mountedRef.current) setSettings(cur => (cur ? { ...cur, idle: prevIdle } : cur))
          showError(e)
        },
      )
      .finally(() => { if (mountedRef.current) setIdleBusy(false) })
  }

  return {
    menuBarIcon: settings?.menuBarIcon ?? true,
    idleStop: settings?.idle.stop ?? true,
    loading: loading || settings === null,
    menuBarBusy,
    idleBusy,
    toggleMenuBar,
    toggleIdleStop,
  }
}

function useOnboardingTelemetry() {
  const [view, setView] = useState<TelemetryView | null>(null)
  const [optIn, setOptIn] = useState(false)
  const [previewOpen, setPreviewOpen] = useState(false)
  const mountedRef = useRef(true)
  const submittedRef = useRef(false)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => {
    let active = true
    let receivedLive = false
    const unsub = subscribeTelemetryState(next => {
      if (!active) return
      receivedLive = true
      setView(next)
    })
    api.telemetryState().then(
      next => { if (active && !receivedLive) setView(next) },
      () => {},
    )
    return () => {
      active = false
      unsub()
    }
  }, [])

  const openPreview = () => {
    api.telemetryState().then(
      fresh => {
        if (!mountedRef.current) return
        setView(fresh)
        if (!fresh.envDisabled) setPreviewOpen(true)
      },
      () => { if (mountedRef.current) setPreviewOpen(true) },
    )
  }

  const enableIfOptedIn = () => {
    if (!optIn || submittedRef.current) return
    submittedRef.current = true
    if (view) {
      if (view.envDisabled) return
      api.setTelemetry(true, true).then(publishTelemetryState, () => { submittedRef.current = false })
      return
    }
    api.telemetryState().then(fresh => {
      if (fresh.envDisabled) return
      return api.setTelemetry(true, true).then(publishTelemetryState)
    }).catch(() => { submittedRef.current = false })
  }

  return { view, optIn, setOptIn, previewOpen, setPreviewOpen, openPreview, enableIfOptedIn }
}

function OnboardingHeader({ onLanguageChange }: { onLanguageChange: (next: Lang) => void }) {
  const languageOptions = LANGS.map(item => ({ ...item, icon: <GlobeIcon /> }))
  return (
    <header className="flex items-center justify-between gap-3">
      <Wordmark />
      <OptionSelect<Lang>
        label={t('Language')}
        className="w-36"
        value={lang()}
        options={languageOptions}
        onChange={onLanguageChange}
      />
    </header>
  )
}

export function OnboardingScreen({
  initialSettings, hasProfiles, onDone, onCreateFirstProfile, onConnectServer, onSkip,
}: {
  initialSettings?: AppSettings | null
  hasProfiles?: boolean
  onDone: () => void
  onCreateFirstProfile?: () => void
  onConnectServer?: () => void
  onSkip: () => void
}) {
  const initialDraft = readOnboardingDraft()
  const [step, setStep] = useState<OnboardingStep>(() => initialDraft?.step ?? 1)
  const [mode, setMode] = useState<OnboardingMode>(() => initialDraft?.mode ?? 'local')
  const img = useOnboardingImage(initialSettings)
  const look = useAppearance()
  const { state: profilesState } = useProfiles()
  const behavior = useOnboardingBehavior(initialSettings)
  const telemetry = useOnboardingTelemetry()
  const noProfiles = hasProfiles !== undefined
    ? !hasProfiles
    : (profilesState.status === 'ready' && profilesState.profiles.length === 0)

  const handleStep1Primary = () => {
    if (mode === 'local' && !img.isReady && !img.running && !img.importing) {
      if (img.available) img.startDownload()
      else if (img.localImage) img.installLocal()
    }
    setStep(2)
  }

  const handleLanguageChange = (next: Lang) => {
    if (next === lang()) return
    writeOnboardingDraft({ step, mode })
    api.setLanguage(next).then(() => setLang(next), (e: unknown) => showError(e))
  }

  const handlePickUiSize = (uiSize: number) => {
    saveAppearance({ ...look, uiSize })
    api.setUiSize(uiSize).catch((e: unknown) => showError(e))
  }

  const handleSkip = () => {
    markOnboardingDone()
    clearOnboardingDraft()
    markImageGateDismissed()
    onSkip()
  }

  const handleFinish = () => {
    markOnboardingDone()
    clearOnboardingDraft()
    markImageGateDismissed()
    telemetry.enableIfOptedIn()
    if (mode === 'server') {
      if (onConnectServer) onConnectServer()
      else onDone()
      return
    }
    if (img.isReady && noProfiles && onCreateFirstProfile) { onCreateFirstProfile(); return }
    onDone()
  }

  return (
    <div
      data-start-screen
      data-image-gate
      data-onboarding
      className="fixed inset-0 z-sheet flex flex-col items-center overflow-y-auto bg-chrome px-6 pt-12 pb-8"
    >
      <div data-tauri-drag-region aria-hidden className="fixed inset-x-0 top-0 h-(--workspace-topbar-height)" />

      <div className="my-auto w-full max-w-dialog-md animate-enter motion-reduce:animate-none">
        <OnboardingHeader onLanguageChange={handleLanguageChange} />
        <OnboardingStepNav step={step} onSelectStep={setStep} />

        {step === 1 ? (
          <EnvironmentStep
            mode={mode} onModeChange={setMode} downloadState={img.d} isReady={img.isReady}
            localImage={img.localImage} importing={img.importing} importError={img.importError}
            onImport={img.importImage} onPrimary={handleStep1Primary} onSkip={handleSkip}
          />
        ) : step === 2 ? (
          <LookAndFeelStep
            mode={mode} downloadState={img.d} isReady={img.isReady} importing={img.importing}
            look={look} onPickColors={colors => saveAppearance({ ...look, colors })} onPickUiSize={handlePickUiSize}
            menuBarIcon={behavior.menuBarIcon} idleStop={behavior.idleStop} settingsLoading={behavior.loading}
            menuBarBusy={behavior.menuBarBusy} idleBusy={behavior.idleBusy}
            onToggleMenuBar={behavior.toggleMenuBar} onToggleIdleStop={behavior.toggleIdleStop}
            onBack={() => setStep(1)} onNext={() => setStep(3)} onSkip={handleSkip}
          />
        ) : (
          <ReadyStep
            mode={mode} downloadState={img.d} isReady={img.isReady} ended={endedLine(img.d.download)}
            noProfiles={noProfiles} localImage={img.localImage} importing={img.importing}
            importError={img.importError} telemetryView={telemetry.view} telemetryOptIn={telemetry.optIn}
            onTelemetryOptInChange={telemetry.setOptIn} onPreviewJson={telemetry.openPreview}
            onStartDownload={img.startDownload} onRetryOffer={img.retryOffer} onInstallLocal={img.installLocal}
            onImport={img.importImage} onBack={() => setStep(2)} onFinish={handleFinish}
          />
        )}
      </div>

      <TelemetryPreviewDialog
        open={telemetry.previewOpen}
        view={telemetry.view}
        onClose={() => telemetry.setPreviewOpen(false)}
      />
    </div>
  )
}
