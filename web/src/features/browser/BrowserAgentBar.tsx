/* Compact toolbar indicator & instant Stop/Resume control shown in the browser
   pane and standalone window when AI agent browser control is enabled (ADR 0031). */
import { useEffect, useRef, useState } from 'react'
import { BotIcon, PlayIcon, SquareIcon } from 'lucide-react'

import { api, type AgentBrowserStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Hint } from '~/shared/ui/hint'

/** While the agent can act and the person is in this window. */
const FAST_POLL_MS = 2_500
/** Any other time the window is shown: agent control turned on elsewhere
 *  (the main window) shows its bar and Stop button without a click here. */
const SLOW_POLL_MS = 10_000

/** The agent's status for the bar: asked at once, then every `FAST_POLL_MS`
 *  while agent control is on and this window has focus, every `SLOW_POLL_MS`
 *  while it is only shown, and not at all while it is hidden. Focus, showing
 *  the window and a profiles change ask at once. */
function useAgentStatus(profileId: string | undefined) {
  const [status, setStatus] = useState<AgentBrowserStatus | null>(null)
  const [busy, setBusy] = useState(false)
  const seqRef = useRef(0)
  const mutatingRef = useRef(false)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => {
    let gone = false
    let enabled = false
    let timer: number | null = null
    let every = 0
    mutatingRef.current = false
    const schedule = () => {
      const next = document.hidden ? 0 : enabled && document.hasFocus() ? FAST_POLL_MS : SLOW_POLL_MS
      if (next === every) return
      if (timer !== null) window.clearInterval(timer)
      every = next
      timer = next ? window.setInterval(refresh, next) : null
    }
    function refresh() {
      if (document.hidden || mutatingRef.current) return
      const seq = ++seqRef.current
      api.browserAgentStatus(profileId).then(
        next => {
          if (gone || mutatingRef.current || seqRef.current !== seq) return
          setStatus(next)
          enabled = next.enabled
          schedule()
        },
        () => { /* browser window closing or stopped */ },
      )
    }
    const wake = () => {
      schedule()
      refresh()
    }
    refresh()
    schedule()
    document.addEventListener('visibilitychange', wake)
    window.addEventListener('focus', wake)
    window.addEventListener('blur', schedule)
    const offProfiles = api.onProfiles(refresh)
    return () => {
      gone = true
      seqRef.current += 1
      mutatingRef.current = false
      if (timer !== null) window.clearInterval(timer)
      document.removeEventListener('visibilitychange', wake)
      window.removeEventListener('focus', wake)
      window.removeEventListener('blur', schedule)
      offProfiles()
    }
  }, [profileId])

  const mutate = (run: () => Promise<AgentBrowserStatus>) => {
    if (busy) return
    setBusy(true)
    mutatingRef.current = true
    const seq = ++seqRef.current
    run()
      .then(
        next => {
          if (mountedRef.current && seqRef.current === seq) setStatus(next)
        },
        (e: unknown) => showError(e),
      )
      .finally(() => {
        if (seqRef.current === seq) mutatingRef.current = false
        if (mountedRef.current) setBusy(false)
      })
  }

  return { status, busy, mutate }
}

export function BrowserAgentBar({ profileId }: { profileId?: string }) {
  const { status, busy, mutate } = useAgentStatus(profileId)

  if (!status?.enabled) return null

  const stop = () => mutate(() => api.browserAgentStop(profileId, false))
  const resume = () => mutate(() => api.browserAgentResume(profileId))

  if (status.paused) {
    return (
      <div className="flex items-center gap-1.5 pr-1">
        <Hint text={t('The AI agent can\'t use this browser until you resume it')}>
          <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
            <BotIcon aria-hidden className="size-3.5" />
            <span>{t('Agent paused')}</span>
          </span>
        </Hint>
        <Button size="xs" variant="outline" disabled={busy} onClick={resume}>
          <PlayIcon aria-hidden />
          {t('Resume agent')}
        </Button>
      </div>
    )
  }

  return (
    <div className="flex items-center gap-1.5 pr-1">
      <Hint text={status.active ? t('An AI agent is using this browser now') : t('An AI agent may use this browser when it needs to')}>
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        {status.active ? <Dot tone="active" /> : <BotIcon aria-hidden className="size-3.5" />}
        <span className={status.active ? 'text-foreground' : undefined}>
          {status.active ? t('Agent active') : t('Agent ready')}
        </span>
      </span>
      </Hint>
      <Hint wrap text={t('Take the browser back from the AI agent right away')}>
      <Button size="xs" variant="outline" disabled={busy} onClick={stop}>
        <SquareIcon aria-hidden />
        {t('Stop agent')}
      </Button>
      </Hint>
    </div>
  )
}
