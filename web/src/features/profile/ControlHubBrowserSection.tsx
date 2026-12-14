/* Compact «Isolated Browser» work block for the Control Hub (T3/OpenCode Carbon):
   one calm hairline-bordered strip (default ON for Private Browser, optional via
   Customize hub for any profile) with live status/persona summary and a single
   action strip: Open Browser, Vault, Session transfer, Identity, and Settings. */
import { useState } from 'react'
import {
  ArrowRightLeftIcon, CompassIcon, CpuIcon, GlobeIcon, KeyRoundIcon, SettingsIcon,
} from 'lucide-react'

import { TransferAccountDialog } from '~/features/transfer'
import type { ProfileDetail } from '~/shared/api'
import { showInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { isPersonaEnabled, isVaultEnabled } from '~/shared/profile-modes'
import { Button } from '~/shared/ui/button'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { VisibleText } from '~/shared/ui/visible-text'

import type { ProfileView } from './profile-view'

function browserStateLabel(profile: ProfileDetail, running: boolean, installed: boolean): string {
  if (profile.browserCap === 'onServer') return t('Unavailable on server')
  if (profile.browserCap === 'noLayer') return t('Needs Browser component')
  if (!installed) return t('Not installed')
  if (profile.browserCap === 'needsRestart') return t('Restart to enable')
  if (running && profile.browserWaiting) return t('Page waiting')
  return running ? t('Ready') : t('Stopped')
}

function personaSummaryText(profile: ProfileDetail): string {
  return [
    profile.device.hostname,
    profile.device.locale.replace(/\.UTF-8$/i, '').replace('_', '-'),
    profile.device.timezone,
  ].filter(Boolean).join(' · ')
}

function BrowserSectionHeader({ statusText, personaText }: {
  statusText: string
  personaText: string
}) {
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
      <CompassIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      <span data-browser-summary className="flex min-w-0 flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
        <span className="shrink-0 font-medium text-foreground">{statusText}</span>
        {personaText ? (
          <>
            <span aria-hidden className="shrink-0">·</span>
            <span className="truncate"><VisibleText text={personaText} /></span>
          </>
        ) : null}
      </span>
    </div>
  )
}

function BrowserPrimaryAction({
  needsInstall,
  needsRestart,
  running,
  disabled,
  startHint,
  onInstall,
  onRestart,
  onOpenBrowser,
}: {
  needsInstall: boolean
  needsRestart: boolean
  running: boolean
  disabled: boolean
  startHint: boolean
  onInstall: () => void
  onRestart?: () => void
  onOpenBrowser: () => void
}) {
  if (needsInstall) {
    return (
      <Button size="compact" variant="outline" onClick={onInstall}>
        <GlobeIcon aria-hidden />
        <span>{t('Install browser')}</span>
      </Button>
    )
  }
  if (needsRestart && running && onRestart) {
    return (
      <Button size="compact" variant="outline" onClick={onRestart}>
        <RestartIcon aria-hidden />
        <span>{t('Restart now')}</span>
      </Button>
    )
  }
  const button = (
    <Button
      size="compact"
      variant="outline"
      className="disabled:text-muted-foreground"
      disabled={disabled}
      onClick={onOpenBrowser}
    >
      <GlobeIcon aria-hidden />
      <span>{t('Open Browser')}</span>
    </Button>
  )
  if (!startHint) return button
  return (
    <Tooltip>
      <TooltipTrigger render={<span className="inline-flex" />}>{button}</TooltipTrigger>
      <TooltipPopup side="bottom">{t('Start the machine first')}</TooltipPopup>
    </Tooltip>
  )
}

export function ControlHubBrowserSection({
  profile,
  running,
  onOpen,
  onRestart,
  onOpenTransfer,
  onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  running: boolean
  onOpen: (view: ProfileView) => void
  onRestart?: () => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
}) {
  const [transferOpen, setTransferOpen] = useState(false)

  const browserInstalled = profile.components.includes('browser')
  const personaEnabled = isPersonaEnabled(profile)
  const vaultEnabled = isVaultEnabled(profile)
  const needsInstall = profile.browserCap === 'noLayer'
    || (!browserInstalled && profile.browserCap !== 'onServer')
  const needsRestart = browserInstalled && profile.browserCap === 'needsRestart'
  const transitioning = profile.state === 'starting' || profile.state === 'stopping'
  const canTransfer = browserInstalled && profile.browserCap !== 'onServer'

  const statusText = browserStateLabel(profile, running, browserInstalled)
  const personaText = personaEnabled ? personaSummaryText(profile) : ''

  const openBrowser = () => {
    if (running) showInProfileBrowser(profile.id)
  }

  const handleReviewTransfer = (transferId: string, profileId: string) => {
    if (onOpenTransfer) onOpenTransfer(transferId, profileId)
    else window.location.hash = `#transfer/${encodeURIComponent(transferId)}/${encodeURIComponent(profileId)}`
  }

  const handleExtensionSettings = () => {
    if (onOpenExtensionSettings) onOpenExtensionSettings()
    else {
      requestSpotlight('settings:browser-extension')
      window.location.hash = '#settings/integrations'
    }
  }

  return (
    <>
      <SettingsSection
        data-control-hub-browser
        aria-label={t('Isolated Browser')}
        title={t('Isolated Browser')}
      >
        <div className="flex flex-col gap-3 px-4 py-3.5">
          <BrowserSectionHeader statusText={statusText} personaText={personaText} />

          <div className="flex flex-wrap items-center gap-1.5">
            <BrowserPrimaryAction
              needsInstall={needsInstall}
              needsRestart={needsRestart}
              running={running}
              disabled={!running || transitioning || profile.browserCap === 'onServer'}
              startHint={!running && profile.browserCap !== 'onServer'}
              onInstall={() => onOpen('browser')}
              onRestart={onRestart}
              onOpenBrowser={openBrowser}
            />

            {vaultEnabled ? (
              <Button size="compact" variant="ghost-muted" onClick={() => onOpen('vault')}>
                <KeyRoundIcon aria-hidden />
                <span>{t('Vault')}</span>
              </Button>
            ) : null}

            {canTransfer ? (
              <Button size="compact" variant="ghost-muted" onClick={() => setTransferOpen(true)}>
                <ArrowRightLeftIcon aria-hidden />
                <span>{t('Session transfer')}</span>
              </Button>
            ) : null}

            {personaEnabled ? (
              <Button size="compact" variant="ghost-muted" onClick={() => onOpen('device')}>
                <CpuIcon aria-hidden />
                <span>{t('Identity')}</span>
              </Button>
            ) : null}

            <Button size="compact" variant="ghost-muted" onClick={() => onOpen('browser')}>
              <SettingsIcon aria-hidden />
              <span>{t('Settings')}</span>
            </Button>
          </div>
        </div>
      </SettingsSection>

      {canTransfer ? (
        <TransferAccountDialog
          open={transferOpen}
          profile={profile}
          onOpenChange={setTransferOpen}
          onReviewTransfer={handleReviewTransfer}
          onOpenExtensionSettings={handleExtensionSettings}
        />
      ) : null}
    </>
  )
}
