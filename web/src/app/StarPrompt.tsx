/* Non-intrusive GitHub Star prompt mounted only in the main window (`App.tsx`).
   Surfaces during a calm 20s idle moment once >= 4 profile starts have occurred
   and at least 12 hours have passed since first seen (at most 1 prompt per
   session), never covering dialogs, onboarding, or the setup gate. «Later» / × /
   Escape snoozes for 7 days (2nd snooze dismisses forever); «Don't show again»
   and «Star on GitHub» dismiss forever. */
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { ExternalLinkIcon, StarIcon, XIcon } from 'lucide-react'

import { api, type ProfileState } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'

import {
  claimSessionPrompt, ensureStarPromptFirstSeen, hasSessionPromptClaimed, isCalmMoment,
  isPreviewStarPromptForced, isStarPromptDismissed, isStarPromptEligible, isStarPromptSnoozed,
  markStarPromptDismissed, readStarPromptStarts, recordProfileTransitions, setStarPromptVisible,
  shouldHandleStarPromptEscape, snoozeStarPrompt, STAR_PROMPT_IDLE_MS, STAR_PROMPT_MIN_AGE_MS,
  STAR_PROMPT_POLL_MS, subscribeSessionPromptClaimed,
} from './star-prompt-model'

function useCalmIdleTrigger(
  eligible: boolean,
  idleMs: number,
  pollMs: number,
  now: () => number,
  onShow: () => void,
  onSuppressedExternally: (reason: 'dismissed' | 'snoozed') => void,
) {
  useEffect(() => {
    if (!eligible) return
    let timer: ReturnType<typeof setTimeout> | null = null
    let lastActivityAt = Date.now()

    const clear = () => {
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
    }
    const schedule = (delay: number) => {
      clear()
      timer = setTimeout(check, Math.max(0, delay))
    }
    const check = () => {
      timer = null
      if (isStarPromptDismissed()) { onSuppressedExternally('dismissed'); return }
      if (isStarPromptSnoozed(now())) { onSuppressedExternally('snoozed'); return }
      if (hasSessionPromptClaimed()) return
      // Pause polling completely while unfocused/hidden; `onWake` resumes on return.
      if (document.visibilityState === 'hidden' || (typeof document.hasFocus === 'function' && !document.hasFocus())) return
      const elapsed = Date.now() - lastActivityAt
      if (elapsed < idleMs) { schedule(idleMs - elapsed); return }
      if (!isCalmMoment()) { schedule(pollMs); return }
      onShow()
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
      clear()
      window.removeEventListener('pointerdown', onActivity, opts)
      window.removeEventListener('keydown', onActivity, opts)
      window.removeEventListener('wheel', onActivity, opts)
      window.removeEventListener('focus', onWake)
      document.removeEventListener('visibilitychange', onWake)
    }
  }, [eligible, idleMs, pollMs, now, onShow, onSuppressedExternally])
}

function StarPromptCard({
  onSnooze,
  onStar,
  onDismissForever,
}: {
  onSnooze: () => void
  onStar: () => void
  onDismissForever: () => void
}) {
  return (
    <aside
      data-star-prompt
      role="region"
      aria-label={t('Enjoying anclav?')}
      className="fixed inset-x-4 bottom-4 ms-auto z-sheet max-w-96 popup-surface rounded-2xl shadow-popup p-4 animate-enter motion-reduce:animate-none"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <StarIcon aria-hidden className="size-4 shrink-0 text-warning-foreground" />
          <h2 className="text-sm font-medium text-foreground">{t('Enjoying anclav?')}</h2>
        </div>
        <Button size="icon-micro" variant="ghost-muted" aria-label={t('Close')} onClick={onSnooze}>
          <XIcon aria-hidden />
        </Button>
      </div>
      <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">
        {t('anclav is open source. A GitHub star helps other developers find it.')}
      </p>
      <div className="mt-3.5 flex items-center gap-2">
        <Button size="sm" variant="outline" className="shrink-0 whitespace-nowrap" onClick={onSnooze}>
          {t('Later')}
        </Button>
        <Button size="sm" variant="default" className="min-w-0 flex-1 whitespace-nowrap" onClick={onStar}>
          <span className="truncate">{t('Star on GitHub')}</span>
          <ExternalLinkIcon aria-hidden className="shrink-0" />
        </Button>
      </div>
      <div className="mt-1.5 flex justify-start">
        <Button size="xs" variant="ghost-muted" className="-ms-2 whitespace-nowrap" onClick={onDismissForever}>
          {t("Don't show again")}
        </Button>
      </div>
    </aside>
  )
}

export function StarPrompt({
  idleMs = STAR_PROMPT_IDLE_MS,
  pollMs = STAR_PROMPT_POLL_MS,
  minAgeMs = STAR_PROMPT_MIN_AGE_MS,
  now = Date.now,
}: {
  idleMs?: number
  pollMs?: number
  minAgeMs?: number
  now?: () => number
}) {
  const { state: list } = useProfiles()
  const forcedPreview = isPreviewStarPromptForced()
  const claimed = useSyncExternalStore(subscribeSessionPromptClaimed, hasSessionPromptClaimed)
  const [dismissed, setDismissed] = useState(() => !forcedPreview && isStarPromptDismissed())
  const [starts, setStarts] = useState(() => readStarPromptStarts())
  const [firstSeen] = useState<number>(() => ensureStarPromptFirstSeen(now()))
  const [visible, setVisible] = useState(() => forcedPreview)
  const [shownThisSession, setShownThisSession] = useState(() => forcedPreview)
  const prevStatesRef = useRef<Map<string, ProfileState> | null>(null)

  useEffect(() => {
    if (list.status !== 'ready') return
    const result = recordProfileTransitions(prevStatesRef.current, list.profiles)
    prevStatesRef.current = result.nextStates
    setStarts(prev => (prev === result.starts ? prev : result.starts))
  }, [list])

  const snooze = useCallback(() => {
    const { dismissedForever } = snoozeStarPrompt(now())
    setShownThisSession(true)
    if (dismissedForever) setDismissed(true)
    setVisible(false)
  }, [now])

  const dismissForever = useCallback(() => {
    markStarPromptDismissed()
    setShownThisSession(true)
    setDismissed(true)
    setVisible(false)
  }, [])

  const show = useCallback(() => {
    if (!claimSessionPrompt()) return
    setShownThisSession(true)
    setVisible(true)
  }, [])

  const handleSuppressedExternally = useCallback((reason: 'dismissed' | 'snoozed') => {
    if (reason === 'dismissed') setDismissed(true)
    else setShownThisSession(true)
  }, [])

  const handleStar = useCallback(() => {
    dismissForever()
    void api.openGithubRepo().catch(showError)
  }, [dismissForever])

  const eligible = !dismissed && !visible && !shownThisSession && !claimed
    && firstSeen > 0 && isStarPromptEligible(starts, now(), undefined, minAgeMs)
  useCalmIdleTrigger(eligible, idleMs, pollMs, now, show, handleSuppressedExternally)

  useEffect(() => {
    if (!visible) return
    const onKey = (e: KeyboardEvent) => {
      if (!shouldHandleStarPromptEscape(e)) return
      e.preventDefault()
      snooze()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [visible, snooze])

  useEffect(() => {
    setStarPromptVisible(visible && !dismissed)
    return () => setStarPromptVisible(false)
  }, [visible, dismissed])

  if (!visible || dismissed) return null

  return <StarPromptCard onSnooze={snooze} onStar={handleStar} onDismissForever={dismissForever} />
}
