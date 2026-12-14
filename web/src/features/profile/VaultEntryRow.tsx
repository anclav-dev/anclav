/* One manual encrypted Profile Vault row with a compact clickable TOTP chip,
   one primary action («Copy password»), and a «⋯» menu for secondary actions
   (docs/DESIGN.md §13; `VaultSection.tsx`). */
import { useEffect, useState } from 'react'
import { CopyIcon, EllipsisIcon, EyeIcon, EyeOffIcon, PencilIcon, Trash2Icon } from 'lucide-react'

import {
  api, type VaultCopyField, type VaultEntryRevealed, type VaultEntrySummary,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

function formatTotp(code: string): string {
  const half = Math.floor(code.length / 2)
  return `${code.slice(0, half)} ${code.slice(half)}`
}

const TOTP_TICK_MS = 500
const TOTP_RETRY_BASE_MS = 1000
const TOTP_RETRY_MAX_MS = 15_000

type LiveTotpState = {
  code: string
  expiresAtMs: number
  remainingSecs: number
}

function remainingSeconds(expiresAtMs: number, nowMs: number): number {
  return Math.max(0, Math.ceil((expiresAtMs - nowMs) / 1000))
}

function LiveTotpChip({
  profileId,
  entryId,
  updatedAtUnix,
  onCopy,
}: {
  profileId: string
  entryId: string
  updatedAtUnix: number
  onCopy: () => void
}) {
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

  if (!totp) return null

  return (
    <Button size="xs" variant="ghost" aria-label={t('Copy 2FA code')} onClick={onCopy}>
      <span className="font-mono text-xs font-medium tracking-wider text-foreground tabular-nums">
        {formatTotp(totp.code)}
      </span>
      <span className="text-2xs text-muted-foreground tabular-nums">{totp.remainingSecs}s</span>
    </Button>
  )
}

export function VaultEntryRow({
  profileId,
  entry,
  revealed,
  revealing,
  onToggleReveal,
  onCopy,
  onEdit,
  onDelete,
}: {
  profileId: string
  entry: VaultEntrySummary
  revealed: VaultEntryRevealed | null
  revealing: boolean
  onToggleReveal: (id: string) => void
  onCopy: (id: string, field: VaultCopyField) => void
  onEdit: (id: string) => void
  onDelete: (entry: VaultEntrySummary) => void
}) {
  return (
    <div className="flex flex-col gap-2.5 px-3 py-3 sm:px-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-baseline gap-2">
            <span className="truncate text-sm font-medium text-foreground">
              <VisibleText text={entry.label} />
            </span>
            {entry.url ? (
              <span className="truncate font-mono text-2xs text-muted-foreground">
                <VisibleText text={entry.url} />
              </span>
            ) : null}
          </div>
          {entry.username ? (
            <span className="truncate font-mono text-xs text-muted-foreground">
              <VisibleText text={entry.username} />
            </span>
          ) : null}
        </div>
        <div className="flex items-center gap-1.5">
          {entry.hasTotp ? (
            <LiveTotpChip
              profileId={profileId}
              entryId={entry.id}
              updatedAtUnix={entry.updatedAtUnix}
              onCopy={() => onCopy(entry.id, 'totp')}
            />
          ) : null}
          {entry.hasSecret ? (
            <Button size="xs" variant="outline" onClick={() => onCopy(entry.id, 'secret')}>
              <CopyIcon aria-hidden />
              {t('Copy password')}
            </Button>
          ) : null}
          <Menu>
            <MenuTrigger
              render={<IconButton size="icon-xs" variant="ghost-muted" label={t('More actions')} />}
            >
              {revealing ? <Spinner /> : <EllipsisIcon aria-hidden />}
            </MenuTrigger>
            <MenuPopup align="end">
              <MenuItem disabled={revealing} onClick={() => onToggleReveal(entry.id)}>
                {revealed ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
                {revealed ? t('Hide entry') : t('Reveal entry')}
              </MenuItem>
              {entry.username ? (
                <MenuItem onClick={() => onCopy(entry.id, 'username')}>
                  <CopyIcon aria-hidden />
                  {t('Copy username')}
                </MenuItem>
              ) : null}
              <MenuItem onClick={() => onEdit(entry.id)}>
                <PencilIcon aria-hidden />
                {t('Edit entry')}
              </MenuItem>
              <MenuSeparator />
              <MenuItem variant="destructive" onClick={() => onDelete(entry)}>
                <Trash2Icon aria-hidden />
                {t('Delete entry')}
              </MenuItem>
            </MenuPopup>
          </Menu>
        </div>
      </div>

      {revealed ? (
        <div className="flex flex-col gap-2 border-t border-border/60 pt-2.5 text-xs">
          {revealed.secret ? (
            <div className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 flex-col gap-0.5">
                <span className="text-2xs text-muted-foreground">{t('Password or secret')}</span>
                <span className="break-all font-mono text-foreground"><VisibleText text={revealed.secret} /></span>
              </div>
              <IconButton size="icon-xs" label={t('Copy password')} onClick={() => onCopy(entry.id, 'secret')}>
                <CopyIcon aria-hidden />
              </IconButton>
            </div>
          ) : null}
          {revealed.notes ? (
            <div className="flex items-start justify-between gap-2 border-t border-border/60 pt-2">
              <div className="flex min-w-0 flex-col gap-0.5">
                <span className="text-2xs text-muted-foreground">{t('Notes or recovery codes')}</span>
                <pre className="whitespace-pre-wrap break-all font-mono text-foreground">
                  <VisibleText text={revealed.notes} />
                </pre>
              </div>
              <IconButton size="icon-xs" label={t('Copy notes')} onClick={() => onCopy(entry.id, 'notes')}>
                <CopyIcon aria-hidden />
              </IconButton>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
