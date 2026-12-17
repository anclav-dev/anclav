/* A server's check in plain words, with a dot for the whole (`server-status`);
   ssh's own words only when the app has none for them. */
import type { ServerView } from '~/shared/api'
import { Dot } from '~/shared/ui/dot'
import { VisibleText } from '~/shared/ui/visible-text'

import { serverStatus, serverToneHint } from './server-status'

export function HealthLine({ server }: { server: ServerView }) {
  const status = serverStatus(server)
  const reason = server.health.state === 'unreachable' ? server.health.reason : null
  return (
    <span className="flex min-w-0 flex-col gap-0.5">
      <span className="flex items-center gap-1.5">
        <Dot tone={status.tone} hint={serverToneHint(server)} />
        <span><VisibleText text={status.title} /></span>
      </span>
      {status.detail ? <span className="text-xs text-muted-foreground"><VisibleText text={status.detail} /></span> : null}
      {reason ? <span className="break-all font-mono text-xs text-muted-foreground"><VisibleText text={reason} /></span> : null}
    </span>
  )
}
