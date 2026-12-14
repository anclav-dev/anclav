/* Calm Geist Dark inline notice shown when a server with auto-start disabled
   rebooted while machines were running on it (ADR 0019, Phase 6). */
import { useState } from 'react'
import { RotateCwIcon } from 'lucide-react'

import type { ServerRestartNotice } from './api'
import { t, tn } from './i18n'
import { dismissServerRestartNotice, startServerRestartWanted } from './server-restarts-store'
import { Alert, AlertAction, AlertDescription } from './ui/alert'
import { Button } from './ui/button'
import { showError } from './ui/error-toast'
import { Spinner } from './ui/spinner'
import { VisibleText } from './ui/visible-text'

export function ServerRestartBanner({ notice }: { notice: ServerRestartNotice }) {
  const [action, setAction] = useState<'idle' | 'starting' | 'dismissing'>('idle')
  const count = notice.profileIds.length
  const busy = action !== 'idle'

  const startAll = () => {
    setAction('starting')
    startServerRestartWanted(notice.serverId).catch(showError).finally(() => setAction('idle'))
  }

  const dismiss = () => {
    setAction('dismissing')
    dismissServerRestartNotice(notice.serverId).catch(showError).finally(() => setAction('idle'))
  }

  const message = tn(
    count,
    {
      one: 'Server «{name}» restarted — {n} machine was running.',
      other: 'Server «{name}» restarted — {n} machines were running.'
    },
    { name: notice.serverName },
  )

  return (
    <Alert>
      <RotateCwIcon aria-hidden />
      <AlertDescription className="text-xs text-foreground">
        <VisibleText text={message} />
      </AlertDescription>
      <AlertAction>
        <Button size="xs" variant="default" disabled={busy} onClick={startAll}>
          {action === 'starting' ? <Spinner /> : null}
          {count === 1 ? t('Start') : t('Start them')}
        </Button>
        <Button size="xs" variant="ghost" disabled={busy} onClick={dismiss}>
          {t('Dismiss')}
        </Button>
      </AlertAction>
    </Alert>
  )
}
