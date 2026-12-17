/* Tor exit controls inside Profile -> Network (`ExitSection.tsx`):
   live «New Tor circuit» rotation (with the refreshed exit country) and
   collapsible Bridges (obfs4 / Snowflake / WebTunnel) configuration. */
import { useEffect, useState } from 'react'
import { RefreshCwIcon, ShieldIcon, WaypointsIcon } from 'lucide-react'

import { api, type ExitAddress, type ProfileDetail } from '~/shared/api'
import { Flag } from '~/shared/ui/flag'
import { t, tn } from '~/shared/i18n'
import { countryName } from '~/shared/profile-words'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { SecretText } from '~/shared/ui/secret-text'
import { SettingsFooter, SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'
import { showToast } from '~/shared/ui/toast'
import { Hint } from '~/shared/ui/hint'

function parseBridgeLines(text: string): string[] {
  return text
    .split('\n')
    .map(line => line.trim())
    .filter(line => line.length > 0 && !line.startsWith('#'))
}

function exitLocationLabel(addr: ExitAddress | null | undefined): string | null {
  if (!addr?.ip) return null
  return addr.country ? countryName(addr.country) : null
}

function TorBridgesFold({ savedBridges, profileId, busy, onSaveBridges }: {
  savedBridges: string[]
  profileId: string
  busy: boolean
  onSaveBridges: (bridges: string[]) => void
}) {
  const savedText = savedBridges.join('\n')
  const syncKey = `${profileId}\u0000${savedText}`
  const [syncedFor, setSyncedFor] = useState(syncKey)
  const [bridgesText, setBridgesText] = useState(savedText)
  const [open, setOpen] = useState(savedBridges.length > 0)

  if (syncedFor !== syncKey) {
    setSyncedFor(syncKey)
    setBridgesText(savedText)
    if (savedBridges.length > 0) setOpen(true)
  }

  const parsedLines = parseBridgeLines(bridgesText)
  const dirty = parsedLines.join('\n') !== savedBridges.join('\n')

  return (
    <FoldRow
      icon={<WaypointsIcon />}
      tone={savedBridges.length > 0 ? 'ok' : 'off'}
      title={t('Bridges (obfs4 / Snowflake)')}
      summary={
        savedBridges.length > 0
          ? tn(savedBridges.length, { one: '{n} bridge configured', other: '{n} bridges configured' })
          : t('Direct Tor guards (no bridges)')
      }
      open={open}
      onOpenChange={setOpen}
    >
      <div className="flex flex-col gap-2 border-t border-border px-3 py-3 sm:px-4">
        <Textarea
          size="sm"
          rows={3}
          className="font-mono text-xs"
          aria-label={t('Tor bridges')}
          placeholder="obfs4 192.0.2.1:443 0123456789ABCDEF0123456789ABCDEF01234567 cert=... iat-mode=0"
          value={bridgesText}
          disabled={busy}
          onChange={e => setBridgesText(e.currentTarget.value)}
        />
        <p className="text-2xs text-muted-foreground">
          {t('Optional. One bridge per line (obfs4, snowflake, or webtunnel). Leave empty for direct Tor guards.')}
        </p>
      </div>
      {dirty ? (
        <SettingsFooter>
          <Button size="xs" variant="outline" className="ms-auto" disabled={busy} onClick={() => onSaveBridges(parsedLines)}>
            {busy ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </SettingsFooter>
      ) : null}
    </FoldRow>
  )
}

export function TorExitRows({ profile, savedHere, busy, onSaveBridges }: {
  profile: ProfileDetail
  savedHere: boolean
  busy: boolean
  onSaveBridges: (bridges: string[]) => void
}) {
  const [rotating, setRotating] = useState(false)
  const [found, setFound] = useState<{ id: string; address: ExitAddress | null } | null>(null)
  const canRotate = profile.state === 'running' && savedHere && !profile.exitChanged

  useEffect(() => {
    if (!canRotate) return
    let live = true
    api.exitAddress(profile.id, false).then(
      address => { if (live) setFound({ id: profile.id, address }) },
      () => { if (live) setFound({ id: profile.id, address: null }) },
    )
    return () => {
      live = false
      setFound(null)
    }
  }, [profile.id, canRotate])

  const rotateCircuit = async () => {
    if (!canRotate || rotating) return
    setRotating(true)
    try {
      await api.newTorCircuit(profile.id)
      const next = await api.exitAddress(profile.id, true)
      setFound({ id: profile.id, address: next })
      showToast(t('New Tor circuit ready'), 'success')
    } catch (e: unknown) {
      showError(e)
    } finally {
      setRotating(false)
    }
  }

  const exitAddr = found?.id === profile.id ? found.address : undefined
  const location = canRotate ? exitLocationLabel(exitAddr) : null

  return (
    <>
      <SettingsRow
        title={t('Tor circuit')}
        icon={<ShieldIcon />}
        description={
          canRotate && exitAddr?.ip ? (
            <span className="inline-flex flex-wrap items-center gap-1.5">
              {location ? <span className="inline-flex items-center gap-1.5"><Flag code={exitAddr.country} />{location}</span> : null}
              <SecretText text={exitAddr.ip} showLabel={t('Show the address')} />
            </span>
          ) : (
            t('All TCP traffic and .onion addresses route over Tor (UDP blocked, zero DNS leaks).')
          )
        }
        control={
          canRotate ? (
            <Hint wrap text={t('Take a new route through Tor; sites see a different address')}>
              <Button size="xs" variant="outline" disabled={busy || rotating} onClick={() => { void rotateCircuit() }}>
                {rotating ? <Spinner /> : <RefreshCwIcon aria-hidden />}
                {t('New Tor circuit')}
              </Button>
            </Hint>
          ) : null
        }
      />
      <TorBridgesFold
        savedBridges={profile.exitView.bridges ?? []}
        profileId={profile.id}
        busy={busy}
        onSaveBridges={onSaveBridges}
      />
    </>
  )
}
