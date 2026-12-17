/* Fail-closed exit IP / country lock row for ExitSection and mismatch warning
   banner shared with ProfileHeader. */
import { useEffect, useState } from 'react'
import { LockIcon } from 'lucide-react'

import {
  api, type ExitAddress, type ExitPin, type ExitPinMode, type PinMismatch, type ProfileDetail,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { useProfileSummary } from '~/shared/profiles-store'
import { Badge } from '~/shared/ui/badge'
import { InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

function pinOptions(): SelectOption<ExitPinMode>[] {
  return [
    { value: 'off', label: t('Off'), tip: t('No check: the exit may change its address or country') },
    { value: 'country', label: t('Same country'), tip: t('Pause the network if the exit\'s country changes') },
    { value: 'ip', label: t('Exact IP'), tip: t('Pause the network if the exit\'s address changes') },
  ]
}

const IPV4_PART = '(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)'
const IPV4_RE = new RegExp(`^${IPV4_PART}(?:\\.${IPV4_PART}){3}$`)
const IPV6_RE = /^[0-9a-fA-F:]+$/
const ISO2_RE = /^[A-Za-z]{2}$/

/** True only when `mismatch.observed` can be saved as a valid pinned IP or ISO-2 country. */
function canAcceptObserved(mismatch: PinMismatch): boolean {
  const value = mismatch.observed.trim()
  if (mismatch.mode === 'country') return ISO2_RE.test(value) && value.toUpperCase() !== 'XX'
  if (IPV4_RE.test(value)) return true
  return value.includes(':') && value.length >= 2 && value.length <= 39 && IPV6_RE.test(value)
}

/** Crisp warning line shown when fail-closed exit pinning paused the network. */
export function PinMismatchBanner({ profileId, mismatch, onChange }: {
  profileId: string
  mismatch: PinMismatch
  onChange: (p: ProfileDetail) => void
}) {
  const [busy, setBusy] = useState(false)
  const acceptable = canAcceptObserved(mismatch)
  const apply = (pin: ExitPin) => {
    setBusy(true)
    api.setExitPin(profileId, pin)
      .then(onChange, (e: unknown) => showError(e))
      .finally(() => setBusy(false))
  }
  const accept = () => apply(
    mismatch.mode === 'ip'
      ? { mode: 'ip', expected: mismatch.observed }
      : { mode: 'country', expected: mismatch.observed.toUpperCase() },
  )
  const headline = mismatch.mode === 'ip'
    ? t('Exit IP changed — network paused')
    : t('Exit country changed — network paused')
  return (
    <p className="flex flex-wrap items-center gap-x-2 text-xs text-warning-foreground">
      <span>
        {headline} (<span className="font-mono">{mismatch.expected} → {mismatch.observed}</span>)
      </span>
      {acceptable ? <InlineButton disabled={busy} onClick={accept}>{t('Accept new exit')}</InlineButton> : null}
      <InlineButton disabled={busy} onClick={() => apply({ mode: 'off' })}>{t('Disable pin')}</InlineButton>
    </p>
  )
}

/** Compact SettingsRow under the exit selector to lock exit country or IP. */
export function ExitPinRow({ profile, disabled, onChange, onFailure }: {
  profile: ProfileDetail
  disabled: boolean
  onChange: (p: ProfileDetail) => void
  onFailure: (e: unknown) => void
}) {
  const summary = useProfileSummary(profile.id)
  const running = (summary?.state ?? profile.state) === 'running'
  const mismatch = running ? (summary ? summary.pinMismatch : profile.pinMismatch) : undefined
  const pending = running && (summary ? summary.exitDown : profile.exitDown) === 'exitPinPending'
  const [observed, setObserved] = useState<{ forId: string; addr: ExitAddress | null } | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!running) return
    let alive = true
    void api.exitAddress(profile.id, false).then(
      addr => { if (alive) setObserved({ forId: profile.id, addr }) },
      () => {},
    )
    return () => { alive = false }
  }, [profile.id, running, profile.exitView])

  const currentObserved = running && observed?.forId === profile.id ? observed.addr : null
  const pin = profile.exitPin
  const pinnedLabel = pin.mode === 'off'
    ? null
    : (pin.expected ?? (pin.mode === 'ip' ? currentObserved?.ip : currentObserved?.country) ?? null)

  const status = mismatch ? (
    <PinMismatchBanner profileId={profile.id} mismatch={mismatch} onChange={onChange} />
  ) : pending ? (
    <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
      <Spinner size="xs" aria-hidden />
      <span>{t('Verifying pinned exit')}</span>
    </p>
  ) : pin.mode !== 'off' && !pin.expected ? (
    <p className="text-xs text-muted-foreground">
      {running ? t('Unverified') : t('Locks on next start')}
    </p>
  ) : undefined

  const pick = (mode: ExitPinMode) => {
    const next: ExitPin = mode === 'off'
      ? { mode: 'off' }
      : mode === 'ip'
        ? { mode: 'ip', ...(currentObserved?.ip ? { expected: currentObserved.ip } : {}) }
        : { mode: 'country', ...(currentObserved?.country ? { expected: currentObserved.country } : {}) }
    setBusy(true)
    onFailure(null)
    api.setExitPin(profile.id, next)
      .then(onChange, onFailure)
      .finally(() => setBusy(false))
  }

  return (
    <SettingsRow
      title={t('Exit lock')}
      icon={<LockIcon />}
      description={t('Pause network if the exit IP or country changes unexpectedly.')}
      status={status}
      control={(
        <div className="flex items-center gap-2">
          {pinnedLabel ? (
            <Badge variant="quiet">
              <span className="font-mono">{pinnedLabel}</span>
            </Badge>
          ) : null}
          <OptionSelect
            label={t('Exit lock')}
            className="w-40"
            value={pin.mode}
            options={pinOptions()}
            onChange={pick}
            disabled={disabled || busy}
          />
        </div>
      )}
    />
  )
}
