/* Opt-in telemetry prompt (Syncthing model: OFF by default, shown only during a
   calm 15s idle moment starting from the 2nd app launch, at most 1 prompt per
   session, when neither answered nor disabled by environment). «Later» / × /
   Escape snooze for the current session only; «Don't show again» and «Enable»
   persist the decision permanently. */
import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type RefObject } from 'react'
import { BarChart3Icon, XIcon } from 'lucide-react'

import { api, type TelemetryView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { publishTelemetryState, subscribeTelemetryState } from '~/shared/telemetry-store'
import { Button, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { TelemetryPreviewDialog } from '~/shared/ui/TelemetryPreviewDialog'
import { onWinEngineBecameRunnable } from '~/shared/win-engine-store'

import {
  claimSessionPrompt, hasSessionPromptClaimed, isCalmMoment, isStarPromptVisible,
  recordAppLaunch, shouldHandleStarPromptEscape, STAR_PROMPT_IDLE_MS, STAR_PROMPT_POLL_MS,
  subscribeSessionPromptClaimed, TELEMETRY_PROMPT_LAUNCH_THRESHOLD,
} from './star-prompt-model'

function useCalmDelayTrigger(
  eligible: boolean,
  idleMs: number,
  pollMs: number,
  onShow: (retry: () => void) => void,
) {
  useEffect(() => {
    if (!eligible) return
    let active = true
    let timer: ReturnType<typeof setTimeout> | null = null
    let lastActivityAt = Date.now()

    const clear = () => {
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
    }
    const schedule = (ms: number) => {
      if (!active) return
      clear()
      timer = setTimeout(check, Math.max(0, ms))
    }
    const retry = () => { schedule(pollMs) }
    const check = () => {
      timer = null
      if (!active || hasSessionPromptClaimed()) return
      if (document.visibilityState === 'hidden' || (typeof document.hasFocus === 'function' && !document.hasFocus())) return
      const elapsed = Date.now() - lastActivityAt
      if (elapsed < idleMs) { schedule(idleMs - elapsed); return }
      if (!isCalmMoment() || isStarPromptVisible()) {
        schedule(pollMs)
        return
      }
      onShow(retry)
    }
    const onActivity = () => {
      lastActivityAt = Date.now()
      schedule(idleMs)
    }
    const onWake = () => {
      if (document.visibilityState === 'hidden') return
      const remaining = idleMs - (Date.now() - lastActivityAt)
      schedule(remaining > 0 ? remaining : pollMs)
    }

    const opts: AddEventListenerOptions = { capture: true, passive: true }
    window.addEventListener('pointerdown', onActivity, opts)
    window.addEventListener('keydown', onActivity, opts)
    window.addEventListener('wheel', onActivity, opts)
    window.addEventListener('focus', onWake)
    document.addEventListener('visibilitychange', onWake)
    schedule(idleMs)

    return () => {
      active = false
      clear()
      window.removeEventListener('pointerdown', onActivity, opts)
      window.removeEventListener('keydown', onActivity, opts)
      window.removeEventListener('wheel', onActivity, opts)
      window.removeEventListener('focus', onWake)
      document.removeEventListener('visibilitychange', onWake)
    }
  }, [eligible, idleMs, pollMs, onShow])
}

function usePromptEscape(active: boolean, onDismiss: () => void) {
  useEffect(() => {
    if (!active) return
    const onKey = (e: KeyboardEvent) => {
      if (!shouldHandleStarPromptEscape(e)) return
      e.preventDefault()
      onDismiss()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [active, onDismiss])
}

function useTelemetrySync(
  setView: (next: TelemetryView) => void,
  onSettled: () => void,
): RefObject<number> {
  const versionRef = useRef(0)

  useEffect(() => subscribeTelemetryState(next => {
    versionRef.current += 1
    setView(next)
    if (next.asked || next.envDisabled) onSettled()
  }), [setView, onSettled])

  useEffect(() => {
    let cancelled = false
    let reqId = 0
    const load = () => {
      const id = ++reqId
      const startVersion = versionRef.current
      api.telemetryState().then(
        next => {
          if (cancelled || id !== reqId || versionRef.current !== startVersion) return
          setView(next)
          if (next.asked || next.envDisabled) onSettled()
        },
        () => {},
      )
    }
    load()
    const offWin = onWinEngineBecameRunnable(load)
    return () => {
      cancelled = true
      offWin()
    }
  }, [setView, onSettled])

  return versionRef
}

function useTelemetryPromptState(delayMs: number, pollMs: number, minLaunches: number) {
  const [launches] = useState(() => recordAppLaunch())
  const claimed = useSyncExternalStore(subscribeSessionPromptClaimed, hasSessionPromptClaimed)
  const [view, setView] = useState<TelemetryView | null>(null)
  const [visible, setVisible] = useState(false)
  const [shownThisSession, setShownThisSession] = useState(false)
  const [dismissed, setDismissed] = useState(false)
  const [saving, setSaving] = useState(false)
  const [previewOpen, setPreviewOpen] = useState(false)
  const mountedRef = useRef(true)
  const checkingRef = useRef(false)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const markSettled = useCallback(() => {
    setPreviewOpen(false)
    setVisible(false)
    setDismissed(true)
  }, [])

  const versionRef = useTelemetrySync(setView, markSettled)

  const show = useCallback((retry: () => void) => {
    if (checkingRef.current) return
    checkingRef.current = true
    const startVersion = versionRef.current
    api.telemetryState().then(
      fresh => {
        if (!mountedRef.current || versionRef.current !== startVersion) return
        setView(fresh)
        if (fresh.asked || fresh.envDisabled) {
          markSettled()
        } else if (!isCalmMoment() || isStarPromptVisible()) {
          retry()
        } else if (claimSessionPrompt()) {
          setShownThisSession(true)
          setVisible(true)
        }
      },
      () => {},
    ).finally(() => { checkingRef.current = false })
  }, [markSettled, versionRef])

  const eligible = view !== null && !view.asked && !view.envDisabled && !dismissed && !visible && !shownThisSession && !claimed && launches >= minLaunches
  useCalmDelayTrigger(eligible, delayMs, pollMs, show)

  const openPreview = useCallback(() => {
    const startVersion = versionRef.current
    api.telemetryState().then(
      fresh => {
        if (!mountedRef.current || versionRef.current !== startVersion) return
        setView(fresh)
        if (fresh.asked || fresh.envDisabled) {
          markSettled()
          return
        }
        setPreviewOpen(true)
      },
      () => { if (mountedRef.current && versionRef.current === startVersion) setPreviewOpen(true) },
    )
  }, [markSettled, versionRef])

  const snooze = useCallback(() => {
    if (saving) return
    setPreviewOpen(false)
    setShownThisSession(true)
    setVisible(false)
  }, [saving])

  const submit = useCallback((enabled: boolean) => {
    if (saving) return
    setSaving(true)
    api.setTelemetry(enabled, true).then(
      next => {
        publishTelemetryState(next)
        if (!mountedRef.current) return
        setView(next)
        markSettled()
      },
      (e: unknown) => {
        if (!mountedRef.current) return
        setSaving(false)
        showError(e)
      },
    )
  }, [saving, markSettled])

  usePromptEscape(visible && !dismissed, snooze)

  return {
    view, visible, dismissed, saving, previewOpen, setPreviewOpen, openPreview, snooze, submit,
  }
}

export function TelemetryPrompt({
  delayMs = STAR_PROMPT_IDLE_MS,
  pollMs = STAR_PROMPT_POLL_MS,
  minLaunches = TELEMETRY_PROMPT_LAUNCH_THRESHOLD,
}: {
  delayMs?: number
  pollMs?: number
  minLaunches?: number
}) {
  const {
    view, visible, dismissed, saving, previewOpen, setPreviewOpen, openPreview, snooze, submit,
  } = useTelemetryPromptState(delayMs, pollMs, minLaunches)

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
          <Button size="icon-micro" variant="ghost-muted" aria-label={t('Close')} disabled={saving} onClick={snooze}>
            <XIcon aria-hidden />
          </Button>
        </div>
        <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">
          {t('Optional anonymous statistics. Off by default — never collects code, paths, keys, or IP.')}
        </p>
        <div className="mt-1.5">
          <InlineButton tone="muted" className="text-xs" disabled={saving} onClick={openPreview}>
            {t('Show JSON')}
          </InlineButton>
        </div>
        <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
          <Button size="xs" variant="ghost-muted" disabled={saving} onClick={() => submit(false)}>
            {t("Don't show again")}
          </Button>
          <div className="flex items-center gap-1.5">
            <Button size="sm" variant="ghost" disabled={saving} onClick={snooze}>
              {t('Later')}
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
