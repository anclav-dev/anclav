/* Compact toolbar indicator & instant Stop/Resume control shown in the browser
   pane and standalone window when AI agent browser control is enabled (ADR 0031). */
import { useEffect, useState } from 'react'
import { BotIcon, PlayIcon, SquareIcon } from 'lucide-react'

import { api, type AgentBrowserStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'

const POLL_MS = 2_500

export function BrowserAgentBar({ profileId }: { profileId?: string }) {
  const [status, setStatus] = useState<AgentBrowserStatus | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    let gone = false
    const refresh = () => {
      api.browserAgentStatus(profileId).then(
        next => { if (!gone) setStatus(next) },
        () => { /* browser window closing or stopped */ },
      )
    }
    refresh()
    const timer = window.setInterval(refresh, POLL_MS)
    return () => {
      gone = true
      window.clearInterval(timer)
    }
  }, [profileId])

  if (!status?.enabled) return null

  const stop = () => {
    if (busy) return
    setBusy(true)
    api.browserAgentStop(profileId, false)
      .then(setStatus, (e: unknown) => showError(e))
      .finally(() => setBusy(false))
  }

  const resume = () => {
    if (busy) return
    setBusy(true)
    api.browserAgentResume(profileId)
      .then(setStatus, (e: unknown) => showError(e))
      .finally(() => setBusy(false))
  }

  if (status.paused) {
    return (
      <div className="flex items-center gap-1.5 pr-1">
        <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
          <BotIcon aria-hidden className="size-3.5" />
          <span>{t('Agent paused')}</span>
        </span>
        <Button size="xs" variant="outline" disabled={busy} onClick={resume}>
          <PlayIcon aria-hidden />
          {t('Resume agent')}
        </Button>
      </div>
    )
  }

  return (
    <div className="flex items-center gap-1.5 pr-1">
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        {status.active ? <Dot tone="active" /> : <BotIcon aria-hidden className="size-3.5" />}
        <span className={status.active ? 'text-foreground' : undefined}>
          {status.active ? t('Agent active') : t('Agent ready')}
        </span>
      </span>
      <Button size="xs" variant="outline" disabled={busy} onClick={stop}>
        <SquareIcon aria-hidden />
        {t('Stop agent')}
      </Button>
    </div>
  )
}
