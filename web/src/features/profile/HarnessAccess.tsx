/* A harness's «Access» in its fold (ADR 0011, ADR 0010): the choice between
   the providers' keys and its own account; signed in, who to (the email or
   name and the plan, as the machine read them from the tool's own files) and
   «Sign out», which forgets the sign-in in the machine once confirmed; not
   signed in, «Sign in», which runs its login in the profile's terminal. */
import { useState } from 'react'
import { LogInIcon } from 'lucide-react'

import { api, type BrowserCap, type HarnessAccount, type HarnessRow, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { accountLine, signInState } from './account-words'
import type { Work } from './providers-work'

const ACCESS = ['key', 'sign-in'] as const

export function HarnessAccess({
  h, work, profileId, accounts, onAccounts, onSignIn, browserCap = 'ready', onProfileChange, onRestart,
}: {
  h: HarnessRow
  work: Work
  profileId: string
  /** Who the machine says is signed in; null until it answered. */
  accounts: HarnessAccount[] | null
  onAccounts: (accounts: HarnessAccount[]) => void
  onSignIn: (login: string) => void
  /** Whether the profile can open its isolated browser right now. */
  browserCap?: BrowserCap
  onProfileChange?: (p: ProfileDetail) => void
  onRestart?: () => void
}) {
  const [asking, setAsking] = useState(false)
  const [leaving, setLeaving] = useState(false)
  const [enablingBrowser, setEnablingBrowser] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const shown = h.signsIn ? 'sign-in' : 'key'
  const state = signInState(h, accounts)
  const signedIn = state !== null && state !== 'needed' ? state.signedIn : null
  const said = signedIn ? <span className="block truncate"><VisibleText text={accountLine(signedIn)} /></span>
    : state === 'needed' ? t('Needs a sign-in') : null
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
        status={work.failed(`${h.id}:access`) ?? (failure ? <FailureNote error={failure} /> : said)}
        control={
          <>
            {h.signsIn && signedIn ? (
              <Button size="xs" variant="outline" disabled={work.busy !== null || leaving}
                onClick={() => setAsking(true)}>
                {leaving ? <Spinner /> : null}
                {t('Sign out')}
              </Button>
            ) : h.signsIn ? (
              <>
                {browserCap === 'notInstalled' ? (
                  <Button size="xs" variant="outline" disabled={work.busy !== null || enablingBrowser}
                    onClick={enableBrowserAndRestart}>
                    {enablingBrowser ? <Spinner /> : null}
                    {t('Enable browser & restart')}
                  </Button>
                ) : null}
                <Button size="xs" variant="outline" disabled={work.busy !== null || enablingBrowser} onClick={() => onSignIn(h.login)}>
                  {t('Sign in')}
                </Button>
                {h.headlessLogin ? (
                  <Button size="xs" variant="outline" disabled={work.busy !== null || enablingBrowser}
                    onClick={() => { if (h.headlessLogin) onSignIn(h.headlessLogin) }}>
                    {t('Headless sign-in')}
                  </Button>
                ) : null}
              </>
            ) : null}
            {h.providers.length > 0 ? (
              <ToggleGroup aria-label={t('Access of {tool}', { tool: h.title })} value={[shown]}
                onValueChange={next => {
                  const picked = ACCESS.find(a => next.includes(a) && a !== shown)
                  if (picked) work.harness(h, picked)
                }}>
                <Toggle value="key" disabled={work.busy !== null}>{t('API key')}</Toggle>
                <Toggle value="sign-in" disabled={work.busy !== null}>{t('Account')}</Toggle>
              </ToggleGroup>
            ) : null}
          </>
        } />
      <ConfirmDialog open={asking} title={t('Sign out of {tool}?', { tool: h.title })} action={t('Sign out')}
        destructive onClose={() => setAsking(false)} onConfirm={signOut}>
        {t('{tool} forgets its sign-in in this machine. To use it again, sign in once more.', { tool: h.title })}
      </ConfirmDialog>
    </>
  )
}
