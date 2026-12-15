/* After the start screen, when the app has no guest image yet (the first run):
   the screen that gets one (`NoImageScreen`). Asked once per launch; «Later»
   leaves the app usable and is remembered across language-switch reloads via
   `sessionStorage` (`image-gate-session.ts`). Can also be reopened on demand
   from the OverviewPage setup banner via `reopenTick`. */
import { lazy, Suspense, useEffect, useRef, useState } from 'react'

import { api } from '~/shared/api'
import { useProfiles } from '~/shared/profiles-store'

import { isImageGateDismissed, markImageGateDismissed } from './image-gate-session'

const NoImageScreen = lazy(() => import('./NoImageScreen').then(m => ({ default: m.NoImageScreen })))

type SetupGateState =
  | { status: 'pending' }
  | { status: 'open'; sshWriteConfig: boolean }
  | { status: 'done' }

export function ImageGate({ reopenTick = 0, onInstalled, onCreateFirstProfile, onConnectServer }: {
  reopenTick?: number
  onInstalled?: () => void
  onCreateFirstProfile?: () => void
  onConnectServer?: () => void
} = {}) {
  const { state } = useProfiles()
  const [gate, setGate] = useState<SetupGateState>(() =>
    isImageGateDismissed() ? { status: 'done' } : { status: 'pending' },
  )
  const lastReopenRef = useRef(0)
  const ready = state.status === 'ready'

  useEffect(() => {
    if (!ready || gate.status !== 'pending' || isImageGateDismissed()) return
    let cancelled = false
    Promise.all([api.appSettings(), api.listServers().catch(() => [])]).then(
      ([s, servers]) => {
        if (cancelled) return
        const hasRemoteServer = servers.some(srv => srv.usable)
        setGate(
          s.image === null && !hasRemoteServer
            ? { status: 'open', sshWriteConfig: s.ssh.writeConfig }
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
        setGate({ status: 'open', sshWriteConfig: s.ssh.writeConfig })
      },
      () => {
        if (cancelled) return
        lastReopenRef.current = reopenTick
        setGate({ status: 'open', sshWriteConfig: false })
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
    <Suspense fallback={<div data-start-screen data-image-gate className="fixed inset-0 z-gate bg-chrome" />}>
      <NoImageScreen
        initialSshConfig={gate.sshWriteConfig}
        hasProfiles={hasProfiles}
        onDone={finish}
        onCreateFirstProfile={onCreateFirstProfile ? () => { finish(); onCreateFirstProfile() } : undefined}
        onConnectServer={onConnectServer ? () => { dismiss(); onConnectServer() } : undefined}
        onLater={dismiss}
      />
    </Suspense>
  )
}
