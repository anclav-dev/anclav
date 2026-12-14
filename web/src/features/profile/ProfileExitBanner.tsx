/* Running-profile exit status banner shown under `ProfileHeader`:
   handles pinned-exit mismatch, pending pin verification, and exit-down
   notices with live «Retry check», «Switch proxy & restart», and «Network» actions. */
import { useEffect, useState } from 'react'

import { api, type ProfileDetail, type SavedProxyView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { exitDownWords } from '~/shared/network-words'
import { InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { PinMismatchBanner } from './ExitPinRow'

/** Shows the pin mismatch banner when paused fail-closed, or the actionable exit-down notice. */
export function ExitStatusNote({ profile, busy, onChange, onNetwork, onRestart }: {
  profile: { id: string; exitDown?: string; pinMismatch?: ProfileDetail['pinMismatch'] }
  busy: boolean
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onRestart: () => void
}) {
  if (profile.pinMismatch) {
    return <PinMismatchBanner profileId={profile.id} mismatch={profile.pinMismatch} onChange={onChange} />
  }
  if (profile.exitDown === 'exitPinPending') {
    return (
      <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <Spinner size="xs" aria-hidden />
        <span>{t('Verifying pinned exit')}</span>
      </p>
    )
  }
  return profile.exitDown ? (
    <ExitDown
      id={profile.id}
      why={profile.exitDown}
      busy={busy}
      onChange={onChange}
      onNetwork={onNetwork}
      onRestart={onRestart}
    />
  ) : null
}

/** The running machine's exit does not connect: rechecks once on show, and
 *  offers «Retry check», quick «Switch proxy & restart» when saved proxies
 *  exist, and «Network». */
function ExitDown({ id, why, busy, onChange, onNetwork, onRestart }: {
  id: string
  why: string
  busy: boolean
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onRestart: () => void
}) {
  const [checking, setChecking] = useState(false)
  const [switching, setSwitching] = useState(false)
  const [proxies, setProxies] = useState<SavedProxyView[]>([])

  useEffect(() => {
    api.checkExit(id).catch(() => {})
    let live = true
    api.listProxies().then(list => { if (live) setProxies(list) }, () => {})
    return () => { live = false }
  }, [id])

  const retryCheck = () => {
    if (checking || switching) return
    setChecking(true)
    api.checkExit(id)
      .catch(showError)
      .finally(() => setChecking(false))
  }

  const switchProxy = (proxy: SavedProxyView) => {
    if (switching || busy) return
    setSwitching(true)
    api.bindSavedProxy(id, proxy.id)
      .then(updated => {
        onChange(updated)
        onRestart()
      }, showError)
      .finally(() => setSwitching(false))
  }

  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-warning-foreground">
      <span>{exitDownWords(why)}</span>
      <InlineButton disabled={checking || switching} onClick={retryCheck} className="gap-1">
        {checking ? <Spinner size="xs" /> : null}
        {t('Retry check')}
      </InlineButton>
      {proxies.length > 0 ? (
        <Menu>
          <MenuTrigger render={<InlineButton tone="picker" disabled={busy || switching} />}>
            {switching ? <Spinner size="xs" /> : null}
            {t('Switch proxy & restart')}
          </MenuTrigger>
          <MenuPopup align="start">
            {proxies.map(px => (
              <MenuItem key={px.id} onClick={() => switchProxy(px)}>
                <VisibleText text={px.name || px.endpoint} />
              </MenuItem>
            ))}
          </MenuPopup>
        </Menu>
      ) : null}
      <InlineButton onClick={onNetwork}>{t('Network')}</InlineButton>
    </div>
  )
}
