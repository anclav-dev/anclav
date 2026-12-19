/* Hooks and phase-label helper for live remote server connection & startup progress (P1.4). */
import { useEffect, useState } from 'react'

import { api, type ProfileConnectPhase } from '~/shared/api'
import { t } from '~/shared/i18n'

/** Subscribes to live backend connection/startup steps for `profileId`. */
export function useProfileConnectStep(profileId: string, active: boolean): ProfileConnectPhase | null {
  const [entry, setEntry] = useState<{ id: string; phase: ProfileConnectPhase } | null>(null)

  useEffect(() => {
    if (!active) return
    const off = api.onProfileConnectStep(step => {
      if (step.profileId !== profileId) return
      if (step.phase === 'ready') setEntry(null)
      else setEntry({ id: profileId, phase: step.phase })
    })
    return () => {
      off()
      setEntry(null)
    }
  }, [profileId, active])

  return active && entry?.id === profileId ? entry.phase : null
}

const REMOTE_OPEN_PANEL_DELAY_MS = 1000

/** Shows the SSH status panel only after 1s so fast loads stay on the skeleton without flashing. */
export function useRemoteOpenProgress(profileId: string, active: boolean): {
  showPanel: boolean
  phase: ProfileConnectPhase | null
} {
  const phase = useProfileConnectStep(profileId, active)
  const [delayedId, setDelayedId] = useState<string | null>(null)
  useEffect(() => {
    if (!active) return
    const timer = setTimeout(() => setDelayedId(profileId), REMOTE_OPEN_PANEL_DELAY_MS)
    return () => {
      clearTimeout(timer)
      setDelayedId(null)
    }
  }, [profileId, active])
  return { showPanel: active && delayedId === profileId, phase }
}

/** Human-readable label for a remote connection/startup phase. */
export function connectPhaseLabel(phase: ProfileConnectPhase | null, starting: boolean): string {
  switch (phase) {
    case 'connecting': return t('Connecting over SSH…')
    case 'checking_part': return t('Checking server part…')
    case 'loading_status': return t('Loading profile state…')
    case 'starting': return t('Starting environment…')
    case 'forwarding': return t('Forwarding local channels…')
    case 'ready': return t('Connected')
    default: return starting ? t('Starting environment…') : t('Connecting to remote server…')
  }
}
