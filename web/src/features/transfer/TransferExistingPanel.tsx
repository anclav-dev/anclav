/* Existing-profile destination panel on `SessionTransferPage`: profile selector,
   side-by-side fingerprint & exit comparison table, readiness guidance, fingerprint
   alignment switch, and Import CTA. */
import { useState } from 'react'
import { AlertTriangleIcon, ArrowRightLeftIcon, RotateCwIcon, SlidersHorizontalIcon } from 'lucide-react'

import {
  api, type PendingTransferDetail, type TransferProfileSnapshot,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { compareTransferToProfile, formatExitSummary, type CompareStatus } from './transfer-compare'
import { Hint } from '~/shared/ui/hint'

function statusIndicator(status: CompareStatus) {
  if (status === 'match') {
    return (
      <Hint text={t('The same as in the browser the logins came from')}>
        <span className="inline-flex items-center justify-end gap-1.5 text-xs text-muted-foreground">
          <Dot tone="ok" aria-hidden />
          {t('Match')}
        </span>
      </Hint>
    )
  }
  if (status === 'differs') {
    return (
      <Hint text={t('Not the same as the source browser; sites may notice and ask you to sign in again')}>
        <span className="inline-flex items-center justify-end gap-1.5 text-xs text-foreground">
          <Dot tone="attention" aria-hidden />
          {t('Differs')}
        </span>
      </Hint>
    )
  }
  return (
    <Hint text={t('The source browser did not tell this')}>
      <span className="inline-flex items-center justify-end gap-1.5 text-xs text-muted-foreground">
        <Dot tone="off" aria-hidden />
        {t('Unknown')}
      </span>
    </Hint>
  )
}

function isProfileReady(profile: TransferProfileSnapshot): boolean {
  return (
    profile.hasBrowser
    && profile.browserCap === 'ready'
    && profile.state === 'running'
  )
}

function ReadinessAlert({ profile, onOpenProfile }: {
  profile: TransferProfileSnapshot
  onOpenProfile: (id: string, view?: 'browser') => void
}) {
  const [busy, setBusy] = useState<'start' | 'enable' | 'restart' | null>(null)

  const start = () => {
    setBusy('start')
    startMachineWithCheck(profile.id).catch(showError).finally(() => setBusy(null))
  }

  const enableBrowser = async () => {
    setBusy('enable')
    try {
      const updated = await api.setBrowserInstalled(profile.id, true, false)
      if (profile.state === 'running' && updated?.browserCap !== 'ready') {
        await api.restartMachine(profile.id)
      } else if (profile.state === 'stopped' || profile.state === 'failed') {
        await startMachineWithCheck(profile.id)
      }
      refreshProfiles()
    } catch (e: unknown) {
      showError(e)
    } finally {
      setBusy(null)
    }
  }

  const restart = () => {
    setBusy('restart')
    api.restartMachine(profile.id)
      .then(() => refreshProfiles(), showError)
      .finally(() => setBusy(null))
  }

  if (profile.browserCap === 'onServer') {
    return (
      <Alert variant="warning">
        <AlertTriangleIcon />
        <AlertDescription>{t('Session transfer is available for local profiles on this computer.')}</AlertDescription>
      </Alert>
    )
  }
  if (profile.browserCap === 'noLayer') {
    return (
      <Alert variant="warning">
        <AlertTriangleIcon />
        <AlertDescription>
          <span className="flex flex-wrap items-center justify-between gap-2">
            <span>{t('This profile does not include the Browser component. Install or update the Browser component first.')}</span>
            <Button size="xs" variant="outline" onClick={() => onOpenProfile(profile.id, 'browser')}>
              {t('Open Browser settings')}
            </Button>
          </span>
        </AlertDescription>
      </Alert>
    )
  }
  if (!profile.hasBrowser || profile.browserCap === 'notInstalled') {
    return (
      <Alert variant="warning">
        <AlertTriangleIcon />
        <AlertDescription>
          <span className="flex flex-wrap items-center justify-between gap-2">
            <span>{t('Enable the Browser module on this profile before importing a session.')}</span>
            <Button size="xs" variant="outline" disabled={busy !== null} onClick={() => { void enableBrowser() }}>
              {busy === 'enable' ? <Spinner /> : <RotateCwIcon aria-hidden />}
              {profile.state === 'running' ? t('Enable browser & restart') : t('Enable browser & start')}
            </Button>
          </span>
        </AlertDescription>
      </Alert>
    )
  }
  if (profile.browserCap === 'needsRestart') {
    return (
      <Alert variant="warning">
        <AlertTriangleIcon />
        <AlertDescription>
          <span className="flex flex-wrap items-center justify-between gap-2">
            <span>{t('Restart this machine so the Browser module becomes active.')}</span>
            <Button size="xs" variant="outline" disabled={busy !== null} onClick={restart}>
              {busy === 'restart' ? <Spinner /> : <RotateCwIcon aria-hidden />}
              {t('Restart machine')}
            </Button>
          </span>
        </AlertDescription>
      </Alert>
    )
  }
  if (profile.state !== 'running') {
    return (
      <Alert variant="warning">
        <AlertTriangleIcon />
        <AlertDescription>
          <span className="flex flex-wrap items-center justify-between gap-2">
            <span>
              {profile.state === 'starting'
                ? t('Machine is starting… import will unlock as soon as it is ready.')
                : t('Start this machine before importing cookies.')}
            </span>
            {profile.state === 'stopped' || profile.state === 'failed' ? (
              <StartButton size="xs" variant="outline" busy={busy === 'start'} disabled={busy !== null} onClick={start}>
                {t('Start machine')}
              </StartButton>
            ) : null}
          </span>
        </AlertDescription>
      </Alert>
    )
  }
  return null
}

function ComparisonTable({ transfer, profile }: {
  transfer: PendingTransferDetail
  profile: TransferProfileSnapshot
}) {
  const rows = compareTransferToProfile(transfer.hints, profile)
  return (
    <div className="overflow-x-auto">
      <table className="w-full border-collapse text-left text-xs">
        <thead>
          <tr className="divide-x divide-border/60 border-b border-border/60 bg-muted/40 text-2xs text-muted-foreground">
            <th className="px-4 py-2.5 font-medium">{t('Property')}</th>
            <th className="px-4 py-2.5 font-medium">{t('Source browser')}</th>
            <th className="px-4 py-2.5 font-medium">{t('Selected profile')}</th>
            <th className="px-4 py-2.5 text-right font-medium">{t('Status')}</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-border/60">
          {rows.map(row => (
            <tr key={row.id} className="divide-x divide-border/60">
              <td className="px-4 py-2.5 text-muted-foreground">{row.label}</td>
              <td className={row.sourceMono ? 'px-4 py-2.5 font-mono text-foreground tabular-nums' : 'px-4 py-2.5 font-sans text-foreground'}>
                <VisibleText text={row.source} />
              </td>
              <td className={row.targetMono ? 'px-4 py-2.5 font-mono text-foreground tabular-nums' : 'px-4 py-2.5 font-sans text-foreground'}>
                <VisibleText text={row.target} />
              </td>
              <td className="px-4 py-2.5 text-right whitespace-nowrap">{statusIndicator(row.status)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

export function TransferExistingPanel({
  transfer,
  profiles,
  selectedProfileId,
  onSelectProfile,
  alignFingerprint,
  onAlignChange,
  selectedCookieCount,
  importing,
  locked = false,
  onImport,
  onOpenProfile,
}: {
  transfer: PendingTransferDetail
  profiles: TransferProfileSnapshot[]
  selectedProfileId: string | null
  onSelectProfile: (id: string) => void
  alignFingerprint: boolean
  onAlignChange: (v: boolean) => void
  selectedCookieCount: number
  importing: boolean
  locked?: boolean
  onImport: () => void
  onOpenProfile: (id: string, view?: 'browser') => void
}) {
  const selected = profiles.find(p => p.id === selectedProfileId) ?? null
  const ready = Boolean(selected && isProfileReady(selected))

  return (
    <SettingsSection title={t('Compare & import')} icon={<ArrowRightLeftIcon />}>
      {profiles.length === 0 ? (
        <SettingsNote>
          <span className="text-xs text-muted-foreground">
            {t('No profiles yet. Switch to New matched profile to create one ready for this session.')}
          </span>
        </SettingsNote>
      ) : (
        <>
          <SettingsRow
            title={t('Target profile')}
            icon={<ArrowRightLeftIcon />}
            status={selected ? (
              <span>
                {t('Network exit')}{': '}
                <span className="font-sans text-foreground"><VisibleText text={formatExitSummary(selected)} /></span>
              </span>
            ) : undefined}
            control={(
              <OptionSelect
                label={t('Target profile')}
                className="w-60"
                value={selected?.id ?? ''}
                options={profiles.map(p => ({ value: p.id, label: p.name }))}
                onChange={onSelectProfile}
              />
            )}
          />
          {selected && !isProfileReady(selected) ? (
            <SettingsNote>
              <ReadinessAlert key={selected.id} profile={selected} onOpenProfile={onOpenProfile} />
            </SettingsNote>
          ) : null}
          {selected ? <ComparisonTable transfer={transfer} profile={selected} /> : null}
          <SettingsRow
            title={t('Align browser fingerprint to this session')}
            icon={<SlidersHorizontalIcon />}
            description={t('Updates browser OS, screen, language and time zone to match the source browser before opening the page.')}
            control={(
              <Switch
                aria-label={t('Align browser fingerprint to this session')}
                checked={alignFingerprint}
                disabled={importing || locked}
                onCheckedChange={onAlignChange}
              />
            )}
          />
          <SettingsFooter>
            <span className="text-xs text-muted-foreground">
              {t('The profile keeps its own network exit and Firefox engine.')}
            </span>
            <Button
              size="sm"
              variant="default"
              className="ms-auto"
              disabled={!ready || selectedCookieCount === 0 || importing || locked}
              onClick={onImport}
            >
              {importing ? <Spinner /> : null}
              {tn(selectedCookieCount, { one: 'Import {n} cookie', other: 'Import {n} cookies' })}
            </Button>
          </SettingsFooter>
        </>
      )}
    </SettingsSection>
  )
}
