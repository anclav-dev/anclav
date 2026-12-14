/* Pure in-app navigation history stack for 2-finger trackpad Back/Forward
   gestures (`useAddress.ts`). Tracks normalized address hashes with bounded
   depth so Back/Forward availability (`canGoBack` / `canGoForward`) is exact. */

export const MAX_NAV_HISTORY = 100

export type NavHistory = {
  readonly entries: readonly string[]
  readonly index: number
}

export function createNavHistory(initialHash: string): NavHistory {
  return { entries: [initialHash], index: 0 }
}

export function pushNavHistory(history: NavHistory, hash: string, replace = false): NavHistory {
  if (history.entries[history.index] === hash) return history
  if (replace) {
    const entries = history.entries.slice()
    entries[history.index] = hash
    return { entries, index: history.index }
  }
  const head = history.entries.slice(0, history.index + 1)
  head.push(hash)
  const overflow = head.length - MAX_NAV_HISTORY
  const entries = overflow > 0 ? head.slice(overflow) : head
  return { entries, index: entries.length - 1 }
}

export function canStepBack(history: NavHistory): boolean {
  return history.index > 0
}

export function canStepForward(history: NavHistory): boolean {
  return history.index < history.entries.length - 1
}

export function stepNavHistory(
  history: NavHistory,
  delta: -1 | 1,
): { history: NavHistory; hash: string | null } {
  const nextIndex = history.index + delta
  if (nextIndex < 0 || nextIndex >= history.entries.length) {
    return { history, hash: null }
  }
  return {
    history: { entries: history.entries, index: nextIndex },
    hash: history.entries[nextIndex] ?? null,
  }
}

/** Reconciles external `popstate` / `hashchange` transitions with our stack. */
export function syncNavHistory(history: NavHistory, hash: string, stateIndex?: unknown): NavHistory {
  if (
    typeof stateIndex === 'number'
    && Number.isInteger(stateIndex)
    && stateIndex >= 0
    && stateIndex < history.entries.length
    && history.entries[stateIndex] === hash
  ) {
    return { entries: history.entries, index: stateIndex }
  }
  if (history.entries[history.index] === hash) return history
  if (history.index > 0 && history.entries[history.index - 1] === hash) {
    return { entries: history.entries, index: history.index - 1 }
  }
  if (history.index + 1 < history.entries.length && history.entries[history.index + 1] === hash) {
    return { entries: history.entries, index: history.index + 1 }
  }
  return pushNavHistory(history, hash)
}
