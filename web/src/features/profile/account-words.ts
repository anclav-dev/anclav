/* Who a harness is signed in to (ADR 0010) and its several accounts (ADR
   0037), kept apart from the components so they are tested alone. */
import {
  api, type HarnessAccount, type HarnessAccountChange, type HarnessAccountSet, type HarnessAccountsView,
  type HarnessRow,
} from '~/shared/api'
import { CoreError } from '~/shared/core-errors'
import { t } from '~/shared/i18n'
import type { WayOut } from '~/shared/ui/failure-note'

import type { Work } from './providers-work'

/** Result of querying the machine's sign-in status for the current profile. */
export type AccountsCheck =
  | { status: 'loading' }
  | { status: 'stopped' }
  | { status: 'failed' }
  | { status: 'ready'; accounts: readonly HarnessAccount[]; unreadable: readonly string[] }

/** Signed in (to this account), confirmed signed out, unreadable/failed check,
 *  stopped machine, loading, or not applicable (`null`). */
export type SignInState = { signedIn: HarnessAccount } | 'needed' | 'unreadable' | 'stopped' | 'loading' | null

export function accountsCheck(
  view: HarnessAccountsView | null,
  failed: boolean,
  running: boolean,
): AccountsCheck {
  if (!running) return { status: 'stopped' }
  if (failed) return { status: 'failed' }
  if (view === null) return { status: 'loading' }
  if (view.stopped) return { status: 'stopped' }
  return { status: 'ready', accounts: view.accounts, unreadable: view.unreadable }
}

export function signInState(h: HarnessRow, check: AccountsCheck): SignInState {
  if (!h.installed || !h.signsIn || !h.tellsSignIn) return null
  switch (check.status) {
    case 'loading': return 'loading'
    case 'stopped': return 'stopped'
    case 'failed': return 'unreadable'
    case 'ready': {
      if (check.unreadable.includes(h.id)) return 'unreadable'
      const account = check.accounts.find(a => a.id === h.id)
      return account ? { signedIn: account } : 'needed'
    }
  }
}

/** The account as one line: its email or name and its plan, or just that it
 *  is signed in when the tool keeps neither. */
export function accountLine(a: HarnessAccount): string {
  const told = [a.who, a.plan].filter((s): s is string => Boolean(s))
  return told.length > 0 ? told.join(' · ') : t('Signed in')
}

/** The most accounts one harness has in a profile (ADR 0037). */
export const ACCOUNTS_MAX = 3
/** The longest name of an account, in characters. */
export const SLOT_NAME_MAX = 40

/** A default name for the `n`-th account. */
export function accountName(n: number): string {
  return t('Account {n}', { n })
}

/** A default name for the next account: the first «Account n» not taken. */
export function nextAccountName(set: HarnessAccountSet | null): string {
  const taken = new Set((set?.slots ?? [{ id: 1, name: accountName(1) }]).map(s => s.name.toLowerCase()))
  for (let n = 2; ; n++) {
    const name = accountName(n)
    if (!taken.has(name.toLowerCase())) return name
  }
}

/** The account in use as one line: its name, then who it is signed in to
 *  (or that it needs a sign-in), when the harness has several. */
export function activeAccountLine(set: HarnessAccountSet | null, said: string | null): string | null {
  const active = set?.slots.find(s => s.id === set.active)
  if (!active) return said
  return said ? `${active.name} · ${said}` : active.name
}

/** The part of the «Providers» section a change of `h`'s accounts reports to. */
export const accountsPart = (h: Pick<HarnessRow, 'id'>) => `${h.id}:accounts`

/** What the «Access» row asks of the person about its accounts. */
export type AccountsAsked = 'add' | 'rename' | 'signOut' | 'leave' | 'leaveAll'

/** A change of a harness's accounts, run as a part of the section's work;
 *  whether it went through. */
export type ChangeAccounts = (change: HarnessAccountChange) => Promise<boolean>

/** The `ChangeAccounts` of `h` in profile `profileId`; `onChanged` runs after
 *  one that went through (who is signed in is asked again). */
export function changeAccounts(work: Work, profileId: string, h: HarnessRow, onChanged: () => void): ChangeAccounts {
  return async change => {
    const done = await work.change(accountsPart(h), () => api.changeHarnessAccounts(profileId, h.id, change))
    if (done === false) return false
    onChanged()
    return true
  }
}

/** Refused because a session runs the agent (it could write its sign-in back). */
export function agentRunning(error: unknown): boolean {
  return error instanceof CoreError && error.code === 'accounts' && error.params.why === 'inUse'
}

/** The way out of that refusal: the profile's processes, where its sessions are. */
export function runningWayOut(error: unknown, onSessions?: () => void): WayOut | undefined {
  return onSessions && agentRunning(error) ? { label: t('Show sessions'), run: onSessions } : undefined
}

/** What leaving the account in use does, in a hint: the first account (the
 *  tool's own place) keeps its history, any other goes with it. */
export function leaveHint(set: HarnessAccountSet): string {
  return set.active === 1
    ? t('Signs out of this account; its history and settings stay')
    : t('Removes this account with its history; the others stay')
}
