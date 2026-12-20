/* Settings → General row controlling how anclav alerts the person when an AI
   agent asks to run or enable a tool on this computer. */
import { useState } from 'react'
import { BellIcon } from 'lucide-react'

import { api, type AppSettings, type ToolAskAlert } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { showError } from '~/shared/ui/error-toast'
import { Hint } from '~/shared/ui/hint'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

const ALERT_MODES: readonly ToolAskAlert[] = ['notify', 'focus', 'both']

function alertLabel(mode: ToolAskAlert): string {
  switch (mode) {
    case 'notify': return t('Notification')
    case 'focus': return t('Bring to front')
    case 'both': return t('Both')
  }
}

function alertHint(mode: ToolAskAlert): string {
  switch (mode) {
    case 'notify': return desktopPlatform() === 'mac'
      ? t('Shows a system notification and a badge on the menu bar icon.')
      : t('Shows a system notification and a badge on the system tray icon.')
    case 'focus': return t('Brings the anclav window to the front right away.')
    case 'both': return t('Shows a system notification and brings the anclav window to the front.')
  }
}

export function ToolAskAlertRow({ value, failed, onChange }: {
  value: ToolAskAlert | null
  failed: boolean
  onChange: (s: AppSettings) => void
}) {
  const [pending, setPending] = useState<ToolAskAlert | null>(null)
  const shown = pending ?? value
  const pick = (next: ToolAskAlert) => {
    if (next === shown) return
    setPending(next)
    api.setToolAskAlert(next).then(
      s => { setPending(null); onChange(s) },
      (e: unknown) => { setPending(null); showError(e) },
    )
  }

  return (
    <SettingsRow
      title={t('Tool requests')}
      icon={<BellIcon />}
      description={t('How anclav alerts you when an AI agent asks to use a tool on this computer.')}
      status={shown ? <span data-tool-ask-status={shown}>{alertHint(shown)}</span> : undefined}
      control={failed ? (
        <ToggleGroup variant="segmented" aria-label={t('Tool requests')} value={[]} disabled>
          {ALERT_MODES.map(mode => (
            <Toggle key={mode} value={mode} disabled>{alertLabel(mode)}</Toggle>
          ))}
        </ToggleGroup>
      ) : shown === null ? (
        <Skeleton className="h-7 w-48" />
      ) : (
        <ToggleGroup
          variant="segmented"
          aria-label={t('Tool requests')}
          disabled={pending !== null}
          value={[shown]}
          onValueChange={next => {
            const picked = ALERT_MODES.find(mode => next.includes(mode) && mode !== shown)
            if (picked) pick(picked)
          }}
        >
          {ALERT_MODES.map(mode => (
            <Hint key={mode} text={alertHint(mode)}>
              <Toggle value={mode}>{alertLabel(mode)}</Toggle>
            </Hint>
          ))}
        </ToggleGroup>
      )}
    />
  )
}
