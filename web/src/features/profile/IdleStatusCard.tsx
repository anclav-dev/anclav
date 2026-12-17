/* Profile System → Auto-stop card: live idle status (locally ticked, zero IPC
   polling), inline `+30 min` snooze during grace, and persisted `Keep awake`
   switch for microVM profiles (ADR 0033). */
import { useState } from 'react'
import { CoffeeIcon, TimerIcon } from 'lucide-react'

import { api, type IdleStatus, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { describeIdleStatus } from '~/shared/idle-status'
import { cn } from '~/shared/lib/cn'
import { useProfileSummary } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'
import { useLiveNow } from '~/shared/use-live-now'
import { Hint } from '~/shared/ui/hint'

const IDLE_TICK_MS = 15_000
const GRACE_TICK_MS = 1_000
const SNOOZE_MINUTES = 30

function dotTone(tone: 'muted' | 'active' | 'warn'): DotTone {
  if (tone === 'warn') return 'attention'
  if (tone === 'active') return 'ok'
  return 'off'
}

function RunningIdleStatus({ idle }: { idle: IdleStatus | undefined }) {
  const intervalMs = idle?.state === 'grace' ? GRACE_TICK_MS : idle?.state === 'idle' ? IDLE_TICK_MS : null
  const nowMs = useLiveNow(intervalMs)

  const status = describeIdleStatus(idle, nowMs)
  return (
    <Hint text={idleHint(idle?.state)}>
    <span className="inline-flex items-center gap-1.5 tabular-nums">
      <Dot tone={dotTone(status.tone)} />
      <span className={cn(
        status.tone === 'warn' && 'font-medium text-warning-foreground',
        status.tone === 'active' && 'text-foreground',
      )}>
        {status.label}
      </span>
    </span>
    </Hint>
  )
}

/** What the idle state means for the machine. */
function idleHint(state: string | undefined): string {
  switch (state) {
    case 'grace': return t('About to stop for being unused: +30 min keeps it on')
    case 'idle': return t('Unused: it stops by itself when the time runs out')
    case 'keep_awake': return t('Never stops by itself for being unused')
    case 'active': return t('Something is working in it, so the timer waits')
    case 'disabled': return t('Stopping unused machines is off in Settings')
    default: return t('When the machine stops by itself for being unused')
  }
}

export function IdleStatusCard({
  profile,
  onChange,
}: {
  profile: ProfileDetail
  onChange: (next: ProfileDetail) => void
}) {
  const summary = useProfileSummary(profile.id)
  const running = (summary?.state ?? profile.state) === 'running'
  const liveIdle = running ? (summary?.idle ?? profile.idle) : undefined
  const persistedKeepAwake = Boolean(summary?.keepAwake ?? profile.keepAwake)

  const [pendingKeepAwake, setPendingKeepAwake] = useState<boolean | null>(null)
  const [snoozing, setSnoozing] = useState(false)

  const keepAwake = pendingKeepAwake ?? persistedKeepAwake
  const inGrace = running && liveIdle?.state === 'grace'

  const toggleKeepAwake = (next: boolean) => {
    if (pendingKeepAwake !== null) return
    setPendingKeepAwake(next)
    api.setProfileKeepAwake(profile.id, next).then(
      updated => { onChange(updated) },
      showError,
    ).finally(() => setPendingKeepAwake(null))
  }

  const snooze = () => {
    if (snoozing) return
    setSnoozing(true)
    api.snoozeProfileIdle(profile.id, SNOOZE_MINUTES).catch(showError).finally(() => setSnoozing(false))
  }

  return (
    <SettingsSection title={t('Auto-stop')} icon={<TimerIcon aria-hidden />}>
      <SettingsRow
        title={t('Idle status')}
        icon={<TimerIcon />}
        description={
          running ? (
            <RunningIdleStatus key={`${liveIdle?.state ?? 'none'}:${liveIdle?.stopAtS ?? ''}`} idle={liveIdle} />
          ) : (
            keepAwake ? t('Keep awake enabled') : t('Idle timer starts when running')
          )
        }
        control={inGrace ? (
          <Hint wrap text={t('Put off the automatic stop by 30 minutes')}>
            <Button size="xs" variant="outline" disabled={snoozing} onClick={snooze}>
              {t('+30 min')}
            </Button>
          </Hint>
        ) : undefined}
      />
      <SettingsRow
        title={t('Keep awake')}
        icon={<CoffeeIcon />}
        description={t('Prevent this machine from stopping automatically while idle.')}
        control={(
          <Switch
            aria-label={t('Keep awake')}
            checked={keepAwake}
            disabled={pendingKeepAwake !== null}
            onCheckedChange={v => toggleKeepAwake(Boolean(v))}
          />
        )}
      />
    </SettingsSection>
  )
}
