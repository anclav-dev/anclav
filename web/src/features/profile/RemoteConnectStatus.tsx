/* Live remote server connection & startup progress UI (P1.4): replaces silent
   grey skeletons when opening or starting a remote profile. */
import { CheckIcon, ServerIcon } from 'lucide-react'

import type { ProfileConnectPhase } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { safeServerAlias } from '~/shared/server-words'
import { Alert, AlertTitle } from '~/shared/ui/alert'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { connectPhaseLabel, useProfileConnectStep } from './remote-connect-hooks'

const OPEN_STEPS: readonly ProfileConnectPhase[] = ['connecting', 'loading_status']

function stepLabel(phase: ProfileConnectPhase): string {
  return phase === 'connecting' ? t('Connecting over SSH') : t('Loading profile state')
}

/** Full-canvas live status panel shown while a remote profile detail loads. */
export function RemoteConnectLoadingPanel({
  profileName,
  serverName,
  phase,
}: {
  profileName?: string
  serverName?: string
  phase: ProfileConnectPhase | null
}) {
  const activeIndex = phase === 'loading_status' ? 1 : 0
  const safeAlias = safeServerAlias(serverName)
  const heading = profileName ? <VisibleText text={profileName} /> : t('Remote profile')

  return (
    <div
      role="status"
      aria-busy="true"
      aria-live="polite"
      data-remote-connect-loading
      className="flex min-h-0 flex-1 items-center justify-center px-6 py-10"
    >
      <div className="flex w-full max-w-md flex-col gap-4 rounded-2xl stage-panel px-5 py-5 animate-enter motion-reduce:animate-none">
        <div className="flex items-center gap-3">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border/60 bg-input/32 text-muted-foreground">
            <ServerIcon aria-hidden className="size-4" />
          </span>
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="truncate text-sm font-medium text-foreground">{heading}</span>
            <span className="truncate text-xs text-muted-foreground">
              {safeAlias
                ? <VisibleText text={safeAlias} />
                : t('Remote server')}
            </span>
          </div>
          <Spinner size="sm" />
        </div>
        <p className="text-xs font-medium text-foreground">{connectPhaseLabel(phase, false)}</p>
        <ul className="flex flex-col gap-1.5 text-xs">
          {OPEN_STEPS.map((step, index) => {
            const done = index < activeIndex
            const current = index === activeIndex
            return (
              <li
                key={step}
                className={cn(
                  'flex items-center gap-2 transition-colors duration-hover ease-out motion-reduce:transition-none',
                  done || current ? 'text-foreground' : 'text-muted-foreground',
                )}
              >
                {done ? (
                  <CheckIcon aria-hidden className="size-3.5 shrink-0 text-foreground" />
                ) : current ? (
                  <Spinner size="xs" />
                ) : (
                  <span aria-hidden className="inline-block size-3.5 shrink-0" />
                )}
                <span>{stepLabel(step)}</span>
              </li>
            )
          })}
        </ul>
      </div>
    </div>
  )
}

/** Inline live-stage alert shown in `ProfileHeader` while starting/restarting a remote profile. */
export function RemoteStartingBanner({
  profileId,
  active,
}: {
  profileId: string
  active: boolean
}) {
  const phase = useProfileConnectStep(profileId, active)
  if (!active) return null
  return (
    <Alert variant="default" role="status" aria-live="polite" data-remote-connect-banner>
      <Spinner size="xs" />
      <AlertTitle>{connectPhaseLabel(phase, true)}</AlertTitle>
    </Alert>
  )
}
