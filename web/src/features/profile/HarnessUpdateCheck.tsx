/* «Check for updates» on a harness (ADR 0011): reads the profile's harnesses
   again against the catalog this app carries and asks whether a newer app is
   out, which is how a newer agent arrives. */
import { useState } from 'react'

import { api, type AppUpdateCheck, type HarnessRow } from '~/shared/api'
import { checkAppUpdate } from '~/shared/app-update-store'
import { t } from '~/shared/i18n'
import { InlineButton } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'

import { updateCheckLine } from './harness-update-words'
import type { Work } from './providers-work'

export function HarnessUpdateCheck({ h, work, profileId }: { h: HarnessRow; work: Work; profileId: string }) {
  const [checking, setChecking] = useState(false)
  const [app, setApp] = useState<{ check: AppUpdateCheck | null } | null>(null)
  const part = `${h.id}:check`
  const check = () => {
    setChecking(true)
    setApp(null)
    void Promise.all([
      work.change(part, () => api.harnesses(profileId)),
      checkAppUpdate({ silent: true }),
    ]).then(([, latest]) => setApp({ check: latest })).finally(() => setChecking(false))
  }
  const line = app ? updateCheckLine(h, app.check) : null
  return (
    <span className="flex min-w-0 flex-col gap-1 text-xs text-muted-foreground">
      <InlineButton disabled={checking || work.busy !== null} onClick={check}>
        {checking ? <Spinner /> : null}
        {t('Check for updates')}
      </InlineButton>
      {line ? <span role="status">{line}</span> : null}
      {work.failed(part) ?? null}
    </span>
  )
}
