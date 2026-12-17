/* A harness's «Access» in its fold (ADR 0011, ADR 0010): the choice between
   the providers' keys and its own account; signed in, who to (the email or
   name and the plan, as the machine read them from the tool's own files) and
   «Sign out», which forgets the sign-in in the machine once confirmed; not
   signed in, «Sign in», which runs its login in the profile's terminal. */
import { useState } from 'react'
import { LogInIcon } from 'lucide-react'

import { api, type BrowserCap, type HarnessAccountSet, type HarnessAccountsView, type HarnessRow, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  type AccountsAsked, type AccountsCheck, type ChangeAccounts, accountLine, accountsPart, changeAccounts, leaveHint,
  runningWayOut, signInState,
} from './account-words'
import { AccountDialogs, AccountSwitcher, AddAccountButton } from './HarnessAccounts'
import type { Work } from './providers-work'
import { Hint } from '~/shared/ui/hint'

const ACCESS = ['key', 'sign-in'] as const

export function HarnessAccess({
  h, work, profileId, accounts, onAccounts, onRetryAccounts, onSignIn, browserCap = 'ready', onProfileChange,
  onRestart, onSessions,
}: {
  h: HarnessRow
  work: Work
  profileId: string
  /** Outcome of checking who is signed in. */
  accounts: AccountsCheck
  onAccounts: (accounts: HarnessAccountsView) => void
  onRetryAccounts?: () => void
  onSignIn: (login: string) => void
  /** Whether the profile can open its isolated browser right now. */
  browserCap?: BrowserCap
  onProfileChange?: (p: ProfileDetail) => void
  onRestart?: () => void
  /** Shows the profile's sessions: the way out of a refusal while the agent runs. */
  onSessions?: () => void
}) {
  const [asked, setAsked] = useState<AccountsAsked | null>(null)
  const [leaving, setLeaving] = useState(false)
  const [enablingBrowser, setEnablingBrowser] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const shown = h.signsIn ? 'sign-in' : 'key'
  const state = signInState(h, accounts)
  const signedIn = typeof state === 'object' && state !== null ? state.signedIn : null
  const unreadable = state === 'unreadable'
  const line = signedIn ? accountLine(signedIn)
    : unreadable ? t('Could not check sign-in')
      : state === 'needed' ? t('Needs a sign-in') : null
  const set = h.signsIn && h.accountsApart ? h.accounts ?? null : null
  const refreshAccounts = () => {
    if (onRetryAccounts) {
      onRetryAccounts()
      return
    }
    api.harnessAccounts(profileId).then(onAccounts, setFailure)
  }
  const change = changeAccounts(work, profileId, h, refreshAccounts)
  const said = set || line ? (
    <AccessStatus h={h} set={set} work={work} signedIn={Boolean(signedIn)} unreadable={unreadable}
      line={line} change={change} ask={setAsked} onRetry={refreshAccounts} />
  ) : null
  const signOut = () => {
    setLeaving(true)
    setFailure(null)
    api.harnessSignOut(profileId, h.id).then(onAccounts, setFailure).finally(() => setLeaving(false))
  }
  const enableBrowserAndRestart = () => {
    if (enablingBrowser) return
    setEnablingBrowser(true)
    setFailure(null)
    api.setBrowserInstalled(profileId, true, false)
      .then(next => {
        refreshProfiles()
        onProfileChange?.(next)
        if (next.state === 'running') {
          if (onRestart) onRestart()
          else void api.restartMachine(profileId).catch(showError)
        }
      }, setFailure)
      .finally(() => setEnablingBrowser(false))
  }
  return (
    <>
      <SettingsRow title={t('Access')} icon={<LogInIcon />}
        description={h.signsIn && !signedIn
          ? (browserCap === 'onServer' || browserCap === 'noLayer'
            ? t('Use an API key or copy the sign-in link')
            : browserCap === 'notInstalled'
              ? t('Enable the profile\'s browser for isolated sign-in, or use an API key')
              : t('The sign-in opens in the profile\'s browser'))
          : undefined}
        status={work.failed(`${h.id}:access`) ?? work.failed(accountsPart(h))
          ?? (failure ? <FailureNote error={failure} wayOut={runningWayOut(failure, onSessions)} /> : said)}
        control={
          <>
            {h.signsIn && signedIn ? (
              <Hint wrap text={set ? leaveHint(set) : undefined}>
                <Button size="xs" variant="outline" disabled={work.busy !== null || leaving}
                  onClick={() => setAsked(set ? 'leave' : 'signOut')}>
                  {leaving ? <Spinner /> : null}
                  {t('Sign out')}
                </Button>
              </Hint>
            ) : h.signsIn && !signedIn ? (
              <SignInButtons h={h} work={work} browserCap={browserCap} enabling={enablingBrowser}
                onEnable={enableBrowserAndRestart} onSignIn={onSignIn} />
            ) : null}
            {h.signsIn && h.accountsApart && !set && signedIn ? <AddAccountButton work={work} ask={setAsked} /> : null}
            {h.providers.length > 0 ? (
              <ToggleGroup aria-label={t('Access of {tool}', { tool: h.title })} value={[shown]}
                onValueChange={next => {
                  const picked = ACCESS.find(a => next.includes(a) && a !== shown)
                  if (picked) work.harness(h, picked)
                }}>
                <Hint text={t('Pay for what you use, with a key from the provider')}>
                  <Toggle value="key" disabled={work.busy !== null}>{t('API key')}</Toggle>
                </Hint>
                <Hint text={t('Use your subscription: sign in to your account')}>
                  <Toggle value="sign-in" disabled={work.busy !== null}>{t('Account')}</Toggle>
                </Hint>
              </ToggleGroup>
            ) : null}
          </>
        } />
      <AccountDialogs h={h} work={work} asked={asked} change={change} onClose={() => setAsked(null)}
        onAdded={() => onSignIn(h.login)} onSignOut={signOut} />
    </>
  )
}

/** «Sign in» through the profile's browser (after turning it on, when it is
 *  off) and, where the tool has one, the sign-in with a link or a code. */
function SignInButtons({ h, work, browserCap, enabling, onEnable, onSignIn }: {
  h: HarnessRow
  work: Work
  browserCap: BrowserCap
  enabling: boolean
  onEnable: () => void
  onSignIn: (login: string) => void
}) {
  return (
    <>
      {browserCap === 'notInstalled' ? (
        <Button size="xs" variant="outline" disabled={work.busy !== null || enabling} onClick={onEnable}>
          {enabling ? <Spinner /> : null}
          {t('Enable browser & restart')}
        </Button>
      ) : null}
      <Hint wrap text={t('Sign in through this profile\'s own browser')}>
        <Button size="xs" variant="outline" disabled={work.busy !== null || enabling} onClick={() => onSignIn(h.login)}>
          {t('Sign in')}
        </Button>
      </Hint>
      {h.headlessLogin ? (
        <Hint wrap text={t('Sign in with a link or a code to paste; no browser needed')}>
          <Button size="xs" variant="outline" disabled={work.busy !== null || enabling}
            onClick={() => { if (h.headlessLogin) onSignIn(h.headlessLogin) }}>
            {t('Headless sign-in')}
          </Button>
        </Hint>
      ) : null}
    </>
  )
}

function AccessStatus({ h, set, work, signedIn, unreadable, line, change, ask, onRetry }: {
  h: HarnessRow
  set: HarnessAccountSet | null
  work: Work
  signedIn: boolean
  unreadable: boolean
  line: string | null
  change: ChangeAccounts
  ask: (what: AccountsAsked) => void
  onRetry: () => void
}) {
  const retryButton = unreadable ? (
    <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
  ) : null
  if (set) {
    return (
      <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
        <AccountSwitcher h={h} set={set} work={work} signedIn={signedIn} change={change} ask={ask} />
        {line ? <span className="truncate">· <VisibleText text={line} /></span> : null}
        {retryButton}
      </span>
    )
  }
  return line ? (
    <span className="inline-flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
      <span className="truncate"><VisibleText text={line} /></span>
      {retryButton}
    </span>
  ) : null
}
