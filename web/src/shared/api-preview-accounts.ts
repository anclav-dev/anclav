/* The browser preview's several accounts of a harness (ADR 0037), kept on
   the preview's harness rows: the core's rules, without a machine. */
import type { HarnessAccountChange, HarnessRow } from './api-types'

/** The harnesses that support several accounts in a profile (ADR 0037). */
export const ACCOUNTS_APART = new Set([
  'claude-code', 'codex', 'antigravity', 'copilot', 'cursor', 'kimi', 'opencode',
])
/** The most accounts one harness has in a profile. */
const ACCOUNTS_MAX = 3

/** Applies `change` to `h`'s accounts as the core would. */
export function changeAccounts(h: HarnessRow, change: HarnessAccountChange): void {
  const set = h.accounts ?? null
  switch (change.do) {
    case 'add': {
      const slots = set?.slots ?? [{ id: 1, name: change.first }]
      if (slots.length >= ACCOUNTS_MAX) throw new Error('a harness has at most 3 accounts')
      const id = [1, 2, 3].find(n => !slots.some(s => s.id === n)) ?? ACCOUNTS_MAX
      h.accounts = { slots: [...slots, { id, name: change.name }], active: id }
      return
    }
    case 'switch':
      if (set) h.accounts = { ...set, active: change.slot }
      return
    case 'rename':
      if (set) h.accounts = { ...set, slots: set.slots.map(s => s.id === change.slot ? { ...s, name: change.name } : s) }
      return
    case 'leave': {
      const left = change.all || !set ? [] : set.slots.filter(s => s.id !== set.active)
      const only = left.length === 1 && left[0]?.id === 1
      h.accounts = left.length === 0 || only ? null : { slots: left, active: left[0]?.id ?? 1 }
    }
  }
}
