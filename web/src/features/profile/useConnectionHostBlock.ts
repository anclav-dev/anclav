/* Shared 1-click Block / Unblock host state for `ConnectionLog` and
   `ConnectionsFullView`: calls `api.changePresets`, shows per-host spinner,
   updates visual state immediately, and propagates updated `ProfileDetail`. */
import { useState } from 'react'

import { api, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

export function normalizeConnectionHost(host: string): string {
  return host.trim().toLowerCase().replace(/\.$/, '')
}

export function useConnectionHostBlock(
  profileId: string,
  blockedHosts?: readonly string[],
  onProfileChange?: (next: ProfileDetail) => void,
) {
  const [busyHost, setBusyHost] = useState<string | null>(null)
  const [overrides, setOverrides] = useState<{ profileId: string; map: Record<string, boolean> }>({
    profileId,
    map: {},
  })

  const activeOverrides = overrides.profileId === profileId ? overrides.map : {}
  const baseBlocked = new Set((blockedHosts ?? []).map(normalizeConnectionHost))

  const isBlocked = (rawHost: string): boolean => {
    const host = normalizeConnectionHost(rawHost)
    if (!host) return false
    if (host in activeOverrides) return Boolean(activeOverrides[host])
    return baseBlocked.has(host)
  }

  const toggleHost = (rawHost: string) => {
    const host = normalizeConnectionHost(rawHost)
    if (!host || busyHost !== null) return
    const nextBlocked = !isBlocked(host)
    setBusyHost(host)
    api.changePresets(profileId, [{ kind: nextBlocked ? 'block' : 'unblock', host }])
      .then(updated => {
        setOverrides(prev => ({
          profileId,
          map: { ...(prev.profileId === profileId ? prev.map : {}), [host]: nextBlocked },
        }))
        onProfileChange?.(updated)
        showToast(nextBlocked ? t('Blocked {host}', { host }) : t('Unblocked {host}', { host }), 'success')
      }, (e: unknown) => showError(e))
      .finally(() => setBusyHost(null))
  }

  return { busyHost, isBlocked, toggleHost }
}
