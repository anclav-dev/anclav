/* Jump & Spotlight state store: lets any cross-section link or button ask the
   destination section or row to scroll smoothly into view and briefly highlight
   itself once when it mounts or is already visible. */

export type SpotlightTarget =
  | 'profile:connect'
  | 'profile:exit'
  | 'profile:resources'
  | 'profile:providers'
  | 'settings:secret-store'
  | 'settings:browser-extension'
  | 'settings:guest-image'
  | 'settings:servers'
  | 'settings:keybinding:lock-all'

/** Pending requests stay claimable long enough for async-loaded sections to mount. */
export const SPOTLIGHT_TTL_MS = 4000

/** How long `data-spotlight="active"` remains on the target element. */
export const SPOTLIGHT_DURATION_MS = 1600

type PendingSpotlight = {
  target: SpotlightTarget
  seq: number
  expiresAt: number
}

let pending: PendingSpotlight | null = null
let lastConsumed: { target: SpotlightTarget; at: number } | null = null
let nextSeq = 0
const listeners = new Set<() => void>()

function activePending(now = Date.now()): PendingSpotlight | null {
  if (pending && pending.expiresAt <= now) pending = null
  return pending
}

/** Schedules a one-shot spotlight for `target` and notifies mounted targets. */
export function requestSpotlight(target: SpotlightTarget, now = Date.now()): number {
  nextSeq += 1
  pending = { target, seq: nextSeq, expiresAt: now + SPOTLIGHT_TTL_MS }
  for (const listener of [...listeners]) listener()
  return nextSeq
}

/** Returns the pending spotlight target without consuming it, or `null` if expired. */
export function peekSpotlight(now = Date.now()): SpotlightTarget | null {
  return activePending(now)?.target ?? null
}

/** True when `target` is either pending or was just claimed for an active spotlight
 *  (so parent effects running after child mount effects do not clobber scroll). */
export function hasSpotlightFor(target: SpotlightTarget, now = Date.now()): boolean {
  if (activePending(now)?.target === target) return true
  return lastConsumed !== null && lastConsumed.target === target && now - lastConsumed.at < SPOTLIGHT_DURATION_MS
}

/** Claims a pending spotlight matching `target` once, returning its sequence id. */
export function consumeSpotlight(target: SpotlightTarget, now = Date.now()): number | null {
  const current = activePending(now)
  if (!current || current.target !== target) return null
  pending = null
  lastConsumed = { target, at: now }
  return current.seq
}

/** Clears any pending or active spotlight bookkeeping (useful for tests and resets). */
export function clearSpotlight(): void {
  pending = null
  lastConsumed = null
}

/** Subscribes to new spotlight requests. */
export function subscribeSpotlight(fn: () => void): () => void {
  listeners.add(fn)
  return () => {
    listeners.delete(fn)
  }
}
