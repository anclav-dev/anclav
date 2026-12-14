/* Who a harness is signed in to (ADR 0010), kept apart from the component so
   it is tested alone. */
import type { HarnessAccount, HarnessRow } from '~/shared/api'
import { t } from '~/shared/i18n'

/** Signed in (to this account), not yet, or the machine cannot tell (or was
 *  not asked: `accounts` is null). */
export type SignInState = { signedIn: HarnessAccount } | 'needed' | null

export function signInState(h: HarnessRow, accounts: readonly HarnessAccount[] | null): SignInState {
  if (!h.installed || !h.signsIn || !h.tellsSignIn || accounts === null) return null
  const account = accounts.find(a => a.id === h.id)
  return account ? { signedIn: account } : 'needed'
}

/** The account as one line: its email or name and its plan, or just that it
 *  is signed in when the tool keeps neither. */
export function accountLine(a: HarnessAccount): string {
  const told = [a.who, a.plan].filter((s): s is string => Boolean(s))
  return told.length > 0 ? told.join(' · ') : t('Signed in')
}
