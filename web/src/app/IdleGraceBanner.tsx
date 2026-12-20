/* Main-window 60-second idle grace warning stack (ADR 0033).
   Mounted only in `App.tsx` (never in browser or tray windows). Runs a
   visibility-aware 1s countdown strictly while at least one microVM is in `grace`. */
import { useState, useSyncExternalStore } from 'react'
import { TimerIcon } from 'lucide-react'

import { api, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { formatCountdown, secondsRemaining, selectGraceProfiles } from '~/shared/idle-status'
import { cn } from '~/shared/lib/cn'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { useLiveNow } from '~/shared/use-live-now'

import { isStarPromptVisible, subscribeStarPromptVisible } from './star-prompt-model'
import { Hint } from '~/shared/ui/hint'

const GRACE_TICK_MS = 1_000
const SNOOZE_MINUTES = 30

function GraceCard({
  profile,
  nowMs,
  busy,
  onSnooze,
  onKeepAwake,
}: {
  profile: ProfileSummary
  nowMs: number
  busy: boolean
  onSnooze: (id: string) => void
  onKeepAwake: (id: string) => void
}) {
  const rem = secondsRemaining(profile.idle?.stopAtS, nowMs)
  const countdown = rem !== null
    ? t('Stopping in {time}', { time: formatCountdown(rem) })
    : t('Stopping soon')

  return (
    <div
      data-idle-grace-card={profile.id}
      className="pointer-events-auto popup-surface rounded-2xl p-4 shadow-popup animate-enter motion-reduce:animate-none"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <TimerIcon aria-hidden className="size-4 shrink-0 text-warning-foreground" />
          <h2 className="truncate text-sm font-medium text-foreground">
            <VisibleText text={profile.name} />
          </h2>
        </div>
        <Hint text={t('Nothing uses this machine, so it turns itself off at zero')}>
          <span className="shrink-0 rounded-xs bg-warning/16 px-1.5 py-0.5 text-2xs font-medium text-warning-foreground tabular-nums">
            {countdown}
          </span>
        </Hint>
      </div>
      <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">
        {t('No activity detected. Extend the timer or keep this machine awake.')}
      </p>
      <div className="mt-3 flex items-center justify-end gap-2">
        <Hint wrap text={t('Put off the automatic stop by 30 minutes')}>
          <Button size="sm" variant="outline" disabled={busy} onClick={() => onSnooze(profile.id)}>
            {t('+30 min')}
          </Button>
        </Hint>
        <Hint wrap text={t('Never stop this machine for being unused; you can change it in its settings')}>
          <Button size="sm" variant="default" disabled={busy} onClick={() => onKeepAwake(profile.id)}>
            {t('Keep awake')}
          </Button>
        </Hint>
      </div>
    </div>
  )
}

function GraceBannerStack({ graceProfiles }: { graceProfiles: readonly ProfileSummary[] }) {
  const nowMs = useLiveNow(GRACE_TICK_MS)
  const starOpen = useSyncExternalStore(subscribeStarPromptVisible, isStarPromptVisible)
  const [busyIds, setBusyIds] = useState<ReadonlySet<string>>(() => new Set())

  const runAction = (id: string, work: () => Promise<unknown>) => {
    if (busyIds.has(id)) return
    setBusyIds(prev => new Set(prev).add(id))
    work().catch(showError).finally(() => {
      setBusyIds(prev => {
        if (!prev.has(id)) return prev
        const next = new Set(prev)
        next.delete(id)
        return next
      })
    })
  }

  return (
    <aside
      data-idle-grace-banner
      role="region"
      aria-label={t('Auto-stop warning')}
      className={cn(
        'pointer-events-none fixed inset-x-4 ms-auto z-sheet flex max-w-90 flex-col gap-2',
        starOpen ? 'bottom-56' : 'bottom-4',
      )}
    >
      {graceProfiles.map(profile => (
        <GraceCard
          key={profile.id}
          profile={profile}
          nowMs={nowMs}
          busy={busyIds.has(profile.id)}
          onSnooze={id => runAction(id, () => api.snoozeProfileIdle(id, SNOOZE_MINUTES))}
          onKeepAwake={id => runAction(id, () => api.setProfileKeepAwake(id, true))}
        />
      ))}
    </aside>
  )
}

export function IdleGraceBanner() {
  const { state } = useProfiles()
  const graceProfiles = state.status === 'ready' ? selectGraceProfiles(state.profiles) : []
  if (graceProfiles.length === 0) return null
  return <GraceBannerStack graceProfiles={graceProfiles} />
}
