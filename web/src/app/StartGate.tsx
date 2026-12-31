/* The start screen over the shell until the first data — the profile list —
   has come from the core (`StartScreen`). The shell is drawn under it all the
   while, so nothing waits once the list is there; when ready, the overlay holds
   briefly if the start was ultra-fast and fades out smoothly so the window
   never jumps or flashes. On Windows desktop, blocking WSL2 setup / lock
   states render a centered Carbon card (`WinEngineBlockingScreen`). */
import { useEffect, useState } from 'react'

import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { isWindowsDesktop } from '~/shared/win-bridge'
import { isWinEngineRunnable, useWinEngineReadiness } from '~/shared/win-engine-store'

import { isPreviewPreloaderForced } from './release-highlights-model'
import {
  msUntilStartScreenCanExit, START_SCREEN_EXIT_MS, START_SCREEN_MIN_MS,
} from './start-screen-delay'
import { StartScreen } from './StartScreen'
import { WinEngineBlockingScreen } from './WinEngineCard'
import { useWinEngineSync } from './win-engine-sync'

type GatePhase = 'active' | 'exiting' | 'gone'

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function PreviewPreloaderDemo({ exitMs }: { exitMs: number }) {
  const [step, setStep] = useState(0)
  const [exiting, setExiting] = useState(false)
  const [gone, setGone] = useState(false)
  const [run, setRun] = useState(0)

  useEffect(() => {
    const t1 = setTimeout(() => setStep(1), 650)
    const t2 = setTimeout(() => setStep(2), 1350)
    const t3 = setTimeout(() => setExiting(true), 2150)
    const t4 = setTimeout(() => setGone(true), 2150 + exitMs)
    return () => { clearTimeout(t1); clearTimeout(t2); clearTimeout(t3); clearTimeout(t4) }
  }, [run, exitMs])

  if (gone) {
    return (
      <div className="fixed right-4 bottom-4 z-gate">
        <Button
          variant="outline"
          size="sm"
          onClick={() => { setStep(0); setExiting(false); setGone(false); setRun(r => r + 1) }}
        >
          Replay startup animation
        </Button>
      </div>
    )
  }
  const labels = [t('Starting…'), t('Starting WSL2 engine…'), t('Loading profiles…')]
  return <StartScreen key={run} status={labels[step]} exiting={exiting} />
}

export function StartGate({
  windowsDesktop = isWindowsDesktop(),
  minShowMs = START_SCREEN_MIN_MS,
  exitMs = START_SCREEN_EXIT_MS,
}: {
  windowsDesktop?: boolean
  minShowMs?: number
  exitMs?: number
} = {}) {
  useWinEngineSync()
  const { state, reload } = useProfiles()
  const readiness = useWinEngineReadiness()
  const [started, setStarted] = useState(false)
  const [phase, setPhase] = useState<GatePhase>('active')
  if (!started && state.status === 'ready') setStarted(true)
  useEffect(() => {
    if (!started || phase !== 'active') return
    if (prefersReducedMotion()) {
      const id = setTimeout(() => setPhase('gone'), 0)
      return () => clearTimeout(id)
    }
    const hold = msUntilStartScreenCanExit(minShowMs)
    const id = setTimeout(() => setPhase('exiting'), hold)
    return () => clearTimeout(id)
  }, [started, phase, minShowMs])
  useEffect(() => {
    if (phase !== 'exiting') return
    const id = setTimeout(() => setPhase('gone'), exitMs)
    return () => clearTimeout(id)
  }, [phase, exitMs])
  if (isPreviewPreloaderForced()) return <PreviewPreloaderDemo exitMs={exitMs} />
  if (
    windowsDesktop
    && readiness !== null
    && readiness.state !== 'checking'
    && readiness.state !== 'not_applicable'
    && !isWinEngineRunnable(readiness)
  ) {
    return <WinEngineBlockingScreen readiness={readiness} />
  }
  if (phase === 'gone') return null
  if (started || state.status === 'ready') {
    return <StartScreen exiting={phase === 'exiting'} />
  }
  if (windowsDesktop && (readiness === null || readiness.state === 'checking')) {
    return <StartScreen status={t('Starting WSL2 engine…')} />
  }
  if (state.status === 'error') return <StartScreen failure={state.message} onRetry={reload} />
  return <StartScreen status={t('Loading profiles…')} />
}
