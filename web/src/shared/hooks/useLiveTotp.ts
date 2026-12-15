/* Shared live RFC 6238 TOTP hook used by both `VaultEntryRow` and
   `BrowserVaultPopover`: tracks wall-clock `expiresAtMs`, refreshes immediately
   on `visibilitychange` or `updatedAtUnix` changes, and retries transient
   failures with bounded exponential backoff so the countdown never freezes at 0s. */
import { useEffect, useState } from 'react'

import { api } from '~/shared/api'

const TOTP_TICK_MS = 500
const TOTP_RETRY_BASE_MS = 1000
const TOTP_RETRY_MAX_MS = 15_000

export type LiveTotpState = {
  code: string
  expiresAtMs: number
  remainingSecs: number
}

function remainingSeconds(expiresAtMs: number, nowMs: number): number {
  return Math.max(0, Math.ceil((expiresAtMs - nowMs) / 1000))
}

export function formatTotpCode(code: string): string {
  const clean = code.replace(/\s+/g, '')
  if (clean.length === 0) return ''
  const half = Math.floor(clean.length / 2)
  return `${clean.slice(0, half)} ${clean.slice(half)}`
}

export function useLiveTotp(profileId: string, entryId: string, updatedAtUnix: number): LiveTotpState | null {
  const [totp, setTotp] = useState<LiveTotpState | null>(null)

  useEffect(() => {
    let active = true
    let inFlight = false
    let retryTimer: number | null = null
    let retryDelayMs = TOTP_RETRY_BASE_MS
    let expiresAtMs: number | null = null

    const clearRetry = () => {
      if (retryTimer !== null) {
        window.clearTimeout(retryTimer)
        retryTimer = null
      }
    }

    const scheduleRetry = () => {
      if (!active || retryTimer !== null) return
      const delay = retryDelayMs
      retryDelayMs = Math.min(retryDelayMs * 2, TOTP_RETRY_MAX_MS)
      retryTimer = window.setTimeout(() => {
        retryTimer = null
        fetchCode()
      }, delay)
    }

    const fetchCode = () => {
      if (!active || inFlight) return
      clearRetry()
      inFlight = true
      api.vaultTotpCode(profileId, entryId).then(
        res => {
          inFlight = false
          if (!active) return
          const now = Date.now()
          const nextExpiresAt = now + Math.max(0, res.remainingSecs) * 1000
          const remaining = remainingSeconds(nextExpiresAt, now)
          expiresAtMs = nextExpiresAt
          retryDelayMs = TOTP_RETRY_BASE_MS
          setTotp({ code: res.code, expiresAtMs: nextExpiresAt, remainingSecs: remaining })
          if (remaining === 0) scheduleRetry()
        },
        () => {
          inFlight = false
          scheduleRetry()
        },
      )
    }

    const syncClock = (immediateOnVisible: boolean) => {
      if (expiresAtMs === null) {
        if (immediateOnVisible) fetchCode()
        return
      }
      const remaining = remainingSeconds(expiresAtMs, Date.now())
      setTotp(prev => (prev && prev.remainingSecs !== remaining ? { ...prev, remainingSecs: remaining } : prev))
      if (remaining === 0 && (immediateOnVisible || retryTimer === null)) {
        fetchCode()
      }
    }

    fetchCode()
    const timer = window.setInterval(() => syncClock(false), TOTP_TICK_MS)
    const onVisibility = () => {
      if (document.visibilityState === 'visible') syncClock(true)
    }
    document.addEventListener('visibilitychange', onVisibility)

    return () => {
      active = false
      clearRetry()
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [profileId, entryId, updatedAtUnix])

  return totp
}
