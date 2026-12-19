/* First-run opt-in telemetry prompt (Syncthing model: OFF by default, shown
   once after a calm delay when neither answered nor disabled by environment,
   with live JSON preview and Escape dismissal). */
import { useCallback, useEffect, useRef, useState } from 'react'
import { BarChart3Icon, XIcon } from 'lucide-react'

import { api, type TelemetryView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { publishTelemetryState, subscribeTelemetryState } from '~/shared/telemetry-store'
import { Button, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { TelemetryPreviewDialog } from '~/shared/ui/TelemetryPreviewDialog'

import { isCalmMoment, isStarPromptVisible, shouldHandleStarPromptEscape } from './star-prompt-model'

const TELEMETRY_PROMPT_DELAY_MS = 3_000
const TELEMETRY_PROMPT_POLL_MS = 1_000

function useCalmDelayTrigger(eligible: boolean, delayMs: number, pollMs: number, onShow: () => void) {
  useEffect(() => {
    if (!eligible) return
    let timer: ReturnType<typeof setTimeout> | null = null

    const clear = () => {
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
    }
    const schedule = (ms: number) => {
      clear()
      timer = setTimeout(check, Math.max(0, ms))
    }
    const check = () => {
      timer = null
      if (document.visibilityState === 'hidden' || (typeof document.hasFocus === 'function' && !document.hasFocus())) return
      if (!isCalmMoment() || isStarPromptVisible()) {
        schedule(pollMs)
        return
      }
      onShow()
    }
    const onWake = () => {
      if (document.visibilityState === 'hidden') return
      schedule(pollMs)
    }

    window.addEventListener('focus', onWake)
    document.addEventListener('visibilitychange', onWake)
    schedule(delayMs)

    return () => {
      clear()
      window.removeEventListener('focus', onWake)
      document.removeEventListener('visibilitychange', onWake)
    }
  }, [eligible, delayMs, pollMs, onShow])
}

function useTelemetryPromptState(delayMs: number, pollMs: number) {
  const [view, setView] = useState<TelemetryView | null>(null)
  const [visible, setVisible] = useState(false)
  const [dismissed, setDismissed] = useState(false)
  const [saving, setSaving] = useState(false)
  const [previewOpen, setPreviewOpen] = useState(false)
  const mountedRef = useRef(true)
  const checkingRef = useRef(false)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => subscribeTelemetryState(next => {
    setView(next)
    if (next.asked || next.envDisabled) {
      setPreviewOpen(false)
      setVisible(false)
      setDismissed(true)
    }
  }), [])

  useEffect(() => {
    let active = true
    api.telemetryState().then(
      next => { if (active) setView(next) },
      () => {},
    )
    return () => { active = false }
  }, [])

  const show = useCallback(() => {
    if (checkingRef.current) return
    checkingRef.current = true
    api.telemetryState().then(
      fresh => {
        if (!mountedRef.current) return
        setView(fresh)
        if (fresh.asked || fresh.envDisabled) {
          setDismissed(true)
          setVisible(false)
        } else {
          setVisible(true)
        }
      },
      () => {},
    ).finally(() => { checkingRef.current = false })
  }, [])

  const eligible = view !== null && !view.asked && !view.envDisabled && !dismissed && !visible
  useCalmDelayTrigger(eligible, delayMs, pollMs, show)

  const openPreview = useCallback(() => {
    api.telemetryState().then(
      fresh => {
        if (!mountedRef.current) return
        setView(fresh)
        if (fresh.asked || fresh.envDisabled) {
          setPreviewOpen(false)
          setDismissed(true)
          setVisible(false)
          return
        }
        setPreviewOpen(true)
      },
      () => { if (mountedRef.current) setPreviewOpen(true) },
    )
  }, [])

  const submit = useCallback((enabled: boolean) => {
    if (saving) return
    setSaving(true)
    api.setTelemetry(enabled, true).then(
      next => {
        publishTelemetryState(next)
        if (!mountedRef.current) return
        setView(next)
        setPreviewOpen(false)
        setDismissed(true)
        setVisible(false)
      },
      (e: unknown) => {
        if (!mountedRef.current) return
        setSaving(false)
        showError(e)
      },
    )
  }, [saving])

  useEffect(() => {
    if (!visible || dismissed) return
    const onKey = (e: KeyboardEvent) => {
      if (!shouldHandleStarPromptEscape(e)) return
      e.preventDefault()
      submit(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [visible, dismissed, submit])

  return {
    view, visible, dismissed, saving, previewOpen, setPreviewOpen, openPreview, submit,
  }
}

export function TelemetryPrompt({
  delayMs = TELEMETRY_PROMPT_DELAY_MS,
  pollMs = TELEMETRY_PROMPT_POLL_MS,
}: {
  delayMs?: number
  pollMs?: number
}) {
  const {
    view, visible, dismissed, saving, previewOpen, setPreviewOpen, openPreview, submit,
  } = useTelemetryPromptState(delayMs, pollMs)

  if (!visible || dismissed || !view) return null

  return (
    <>
      <aside
        data-telemetry-prompt
        role="region"
        aria-label={t('Help improve anclav?')}
        className="fixed inset-x-4 bottom-4 ms-auto z-sheet max-w-96 popup-surface rounded-2xl shadow-popup p-4 animate-enter motion-reduce:animate-none"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <BarChart3Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
            <h2 className="text-sm font-medium text-foreground">{t('Help improve anclav?')}</h2>
          </div>
          <Button size="icon-micro" variant="ghost-muted" aria-label={t('Close')} disabled={saving} onClick={() => submit(false)}>
            <XIcon aria-hidden />
          </Button>
        </div>
        <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">
          {t('Optional anonymous statistics. Off by default — never collects code, paths, keys, or IP.')}
        </p>
        <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
          <InlineButton tone="muted" className="text-xs" disabled={saving} onClick={openPreview}>
            {t('Show JSON')}
          </InlineButton>
          <div className="flex items-center gap-2">
            <Button size="sm" variant="ghost" disabled={saving} onClick={() => submit(false)}>
              {t('No thanks')}
            </Button>
            <Button size="sm" variant="default" disabled={saving} onClick={() => submit(true)}>
              {t('Enable')}
            </Button>
          </div>
        </div>
      </aside>
      <TelemetryPreviewDialog open={previewOpen} view={view} onClose={() => setPreviewOpen(false)} />
    </>
  )
}
