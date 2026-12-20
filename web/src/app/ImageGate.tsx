/* After the start screen, when the app has no guest image yet (the first run):
   opens the 3-step `OnboardingScreen` once (`onboardingDone` in `localStorage`).
   Can also be reopened on demand from the OverviewPage setup banner or a
   missing-image toast via `reopenTick`, which opens `NoImageScreen`. */
import { lazy, Suspense, useEffect, useRef, useState } from 'react'

import { api, type AppSettings } from '~/shared/api'
import { useProfiles } from '~/shared/profiles-store'

import {
  isImageGateDismissed, isOnboardingDone, isPreviewOnboardingForced, markImageGateDismissed, readOnboardingDraft,
} from './image-gate-session'

const OnboardingScreen = lazy(() => import('./OnboardingScreen').then(m => ({ default: m.OnboardingScreen })))
const NoImageScreen = lazy(() => import('./NoImageScreen').then(m => ({ default: m.NoImageScreen })))

type SetupGateState =
  | { status: 'pending' }
  | { status: 'open'; kind: 'onboarding'; initialSettings: AppSettings }
  | { status: 'open'; kind: 'image'; sshWriteConfig: boolean }
  | { status: 'done' }

export function ImageGate({ reopenTick = 0, onInstalled, onCreateFirstProfile, onConnectServer }: {
  reopenTick?: number
  onInstalled?: () => void
  onCreateFirstProfile?: () => void
  onConnectServer?: () => void
} = {}) {
  const { state } = useProfiles()
  const [gate, setGate] = useState<SetupGateState>(() =>
    isImageGateDismissed() || (!isPreviewOnboardingForced() && readOnboardingDraft() === null && isOnboardingDone())
      ? { status: 'done' }
      : { status: 'pending' },
  )
  const lastReopenRef = useRef(reopenTick)
  const ready = state.status === 'ready'

  useEffect(() => {
    const forced = isPreviewOnboardingForced()
    const hasDraft = readOnboardingDraft() !== null
    if (!ready || gate.status !== 'pending' || isImageGateDismissed() || (!forced && !hasDraft && isOnboardingDone())) return
    let cancelled = false
    Promise.all([api.appSettings(), api.listServers().catch(() => [])]).then(
      ([s, servers]) => {
        if (cancelled) return
        const hasRemoteServer = servers.some(srv => srv.usable)
        setGate(
          forced || hasDraft || (s.image === null && !hasRemoteServer)
            ? { status: 'open', kind: 'onboarding', initialSettings: s }
            : { status: 'done' },
        )
      },
      () => { if (!cancelled) setGate({ status: 'done' }) },
    )
    return () => { cancelled = true }
  }, [ready, gate.status])

  useEffect(() => {
    if (reopenTick <= lastReopenRef.current) return
    let cancelled = false
    api.appSettings().then(
      s => {
        if (cancelled) return
        lastReopenRef.current = reopenTick
        setGate({ status: 'open', kind: 'image', sshWriteConfig: s.ssh.writeConfig })
      },
      () => {
        if (cancelled) return
        lastReopenRef.current = reopenTick
        setGate({ status: 'open', kind: 'image', sshWriteConfig: false })
      },
    )
    return () => { cancelled = true }
  }, [reopenTick])

  if (gate.status !== 'open') return null
  const dismiss = () => {
    markImageGateDismissed()
    setGate({ status: 'done' })
  }
  const finish = () => {
    dismiss()
    onInstalled?.()
  }
  const hasProfiles = state.status === 'ready' ? state.profiles.length > 0 : undefined
  return (
    <Suspense fallback={<div data-start-screen data-image-gate className="fixed inset-0 z-sheet bg-chrome" />}>
      {gate.kind === 'onboarding' ? (
        <OnboardingScreen
          initialSettings={gate.initialSettings}
          hasProfiles={hasProfiles}
          onDone={finish}
          onCreateFirstProfile={onCreateFirstProfile ? () => { finish(); onCreateFirstProfile() } : undefined}
          onConnectServer={onConnectServer ? () => { dismiss(); onConnectServer() } : undefined}
          onSkip={dismiss}
        />
      ) : (
        <NoImageScreen
          initialSshConfig={gate.sshWriteConfig}
          hasProfiles={hasProfiles}
          onDone={finish}
          onCreateFirstProfile={onCreateFirstProfile ? () => { finish(); onCreateFirstProfile() } : undefined}
          onConnectServer={onConnectServer ? () => { dismiss(); onConnectServer() } : undefined}
          onLater={dismiss}
        />
      )}
    </Suspense>
  )
}
