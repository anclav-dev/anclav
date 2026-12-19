/* Settings → General → About row for strictly opt-in anonymous usage
   statistics, with live JSON preview and anonymous ID rotation. */
import { useEffect, useState } from 'react'
import { BarChart3Icon } from 'lucide-react'

import { api, type TelemetryView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { publishTelemetryState, subscribeTelemetryState } from '~/shared/telemetry-store'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'
import { TelemetryPreviewDialog } from '~/shared/ui/TelemetryPreviewDialog'
import { showToast } from '~/shared/ui/toast'

export function TelemetryRow() {
  const [state, setState] = useState<TelemetryView | null>(null)
  const [failed, setFailed] = useState(false)
  const [busy, setBusy] = useState(false)
  const [resetting, setResetting] = useState(false)
  const [previewOpen, setPreviewOpen] = useState(false)

  useEffect(() => {
    let active = true
    let receivedLive = false
    const unsub = subscribeTelemetryState(next => {
      if (!active) return
      receivedLive = true
      setFailed(false)
      setState(next)
    })
    api.telemetryState().then(
      next => { if (active && !receivedLive) setState(next) },
      () => { if (active && !receivedLive) setFailed(true) },
    )
    return () => {
      active = false
      unsub()
    }
  }, [])

  const toggle = async (next: boolean) => {
    if (busy || !state || state.envDisabled) return
    setBusy(true)
    try {
      const updated = await api.setTelemetry(next, true)
      setState(updated)
      publishTelemetryState(updated)
    } catch (e: unknown) {
      showError(e)
    } finally {
      setBusy(false)
    }
  }

  const resetId = async () => {
    if (resetting || !state || !state.enabled || state.envDisabled) return
    setResetting(true)
    try {
      const updated = await api.resetTelemetryId()
      setState(updated)
      publishTelemetryState(updated)
      showToast(t('Anonymous ID reset'), 'success')
    } catch (e: unknown) {
      showError(e)
    } finally {
      setResetting(false)
    }
  }

  const description = state?.envDisabled
    ? t('Disabled by DO_NOT_TRACK or ANCLAV_NO_TELEMETRY environment variable.')
    : t('Optional daily counts (OS, version, enabled features). Off by default; never includes code, paths, keys, or IP.')

  return (
    <>
      <SettingsRow
        title={t('Anonymous usage statistics')}
        icon={<BarChart3Icon />}
        description={description}
        control={failed ? (
          <Switch aria-label={t('Anonymous usage statistics')} checked={false} disabled />
        ) : state === null ? (
          <Skeleton className="h-4 w-6" />
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            <Button size="xs" variant="outline" onClick={() => setPreviewOpen(true)}>
              {t('View JSON')}
            </Button>
            <Switch
              aria-label={t('Anonymous usage statistics')}
              checked={state.enabled && !state.envDisabled}
              disabled={busy || state.envDisabled}
              onCheckedChange={v => { void toggle(Boolean(v)) }}
            />
          </div>
        )}
      />
      <TelemetryPreviewDialog
        open={previewOpen}
        view={state}
        resetting={resetting}
        onResetId={() => { void resetId() }}
        onClose={() => setPreviewOpen(false)}
      />
    </>
  )
}
