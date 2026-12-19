/* Pure eligibility, transition tracking, and calm-moment predicates for the
   one-time GitHub Star prompt (`StarPrompt.tsx`). Zero network calls or telemetry. */
import type { ProfileState, ProfileSummary } from '~/shared/api'
import { STORAGE_KEYS, readStored, writeStored, type StorageLike } from '~/shared/storage'

export const STAR_PROMPT_THRESHOLD = 3
export const STAR_PROMPT_IDLE_MS = 15_000
export const STAR_PROMPT_POLL_MS = 2_000

const COUNTABLE_PREV: ReadonlySet<ProfileState> = new Set(['stopped', 'starting', 'failed'])
const INTERACTIVE_TAGS = new Set(['INPUT', 'TEXTAREA', 'SELECT', 'CANVAS', 'IFRAME', 'WEBVIEW'])

export function isStarPromptDismissed(store?: StorageLike | null): boolean {
  return readStored(STORAGE_KEYS.starPromptDismissed, store) === '1'
}

export function markStarPromptDismissed(store?: StorageLike | null): void {
  writeStored(STORAGE_KEYS.starPromptDismissed, '1', store)
}

export function readStarPromptStarts(store?: StorageLike | null): number {
  const raw = readStored(STORAGE_KEYS.starPromptStarts, store)
  if (!raw) return 0
  const parsed = Number.parseInt(raw, 10)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 0
}

/** Tracks genuine non-running (`stopped`/`starting`/`failed`) -> `running` transitions.
 *  The first ready snapshot (`prevStates === null`) only records the baseline so
 *  already-running machines at app launch are never counted. */
export function recordProfileTransitions(
  prevStates: ReadonlyMap<string, ProfileState> | null,
  profiles: readonly Pick<ProfileSummary, 'id' | 'state'>[],
  store?: StorageLike | null,
): { nextStates: Map<string, ProfileState>; starts: number; delta: number } {
  const nextStates = new Map<string, ProfileState>()
  for (const p of profiles) nextStates.set(p.id, p.state)

  const current = readStarPromptStarts(store)
  if (prevStates === null) {
    return { nextStates, starts: current, delta: 0 }
  }

  let delta = 0
  for (const p of profiles) {
    if (p.state !== 'running') continue
    const prev = prevStates.get(p.id)
    if (prev !== undefined && COUNTABLE_PREV.has(prev)) delta += 1
  }

  if (delta > 0 && !isStarPromptDismissed(store)) {
    const nextTotal = current + delta
    writeStored(STORAGE_KEYS.starPromptStarts, String(nextTotal), store)
    return { nextStates, starts: nextTotal, delta }
  }
  return { nextStates, starts: current, delta }
}

/** Browser-preview-only visual inspection helper (`?starPrompt=1`, never active in Tauri). */
export function isPreviewStarPromptForced(): boolean {
  if (typeof window === 'undefined' || '__TAURI_INTERNALS__' in window) return false
  return new URLSearchParams(window.location.search).get('starPrompt') === '1'
}

/** True when focus is inside a terminal, browser, form control, canvas, webview, iframe, or editable area. */
export function isInteractiveFocusTarget(el: Element | null): boolean {
  if (!el) return false
  if (INTERACTIVE_TAGS.has(el.tagName.toUpperCase())) return true
  if ((el as HTMLElement).isContentEditable === true) return true
  if (el.closest('[contenteditable=""], [contenteditable="true"]') !== null) return true
  if (el.closest('[data-terminal-host], [data-terminal-drawer], [data-browser-surface], [data-browser-workspace]') !== null) return true
  return false
}

/** True when the window is visible & focused, no modal/gate is open, and focus is outside interactive inputs/terminals/browser. */
export function isCalmMoment(doc: Document = document): boolean {
  if (doc.visibilityState === 'hidden') return false
  if (typeof doc.hasFocus === 'function' && !doc.hasFocus()) return false
  if (doc.querySelector('[role="dialog"], [role="alertdialog"], [data-image-gate], [data-start-screen], [data-idle-grace-banner], [data-telemetry-prompt]') !== null) return false
  if (isInteractiveFocusTarget(doc.activeElement)) return false
  return true
}

/** True when `Escape` should dismiss the visible star prompt without colliding with dialogs, popups, or IME. */
export function shouldHandleStarPromptEscape(e: KeyboardEvent, doc: Document = document): boolean {
  if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing) return false
  if (doc.querySelector('[role="dialog"], [role="alertdialog"], [data-slot="menu-popup"], [data-slot="select-popup"], [data-slot="popover-popup"]') !== null) return false
  return true
}

let starPromptVisible = false
const starPromptListeners = new Set<() => void>()

export function setStarPromptVisible(visible: boolean): void {
  if (starPromptVisible === visible) return
  starPromptVisible = visible
  for (const listener of starPromptListeners) listener()
}

export function subscribeStarPromptVisible(listener: () => void): () => void {
  starPromptListeners.add(listener)
  return () => { starPromptListeners.delete(listener) }
}

export function isStarPromptVisible(): boolean {
  return starPromptVisible
}
