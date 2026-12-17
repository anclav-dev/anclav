/* The profile page's «Browser» block (variant B3, app-handoff/browser-block):
   one row — how the browser stands in plain words, the quiet ways into its
   Vault, Session transfer, Identity and settings (icons with their names on
   hover), then «Open» (or «Start» while the machine is off) — the notice
   while a program in the machine asks to open a page, and the browser's open
   tabs (`BrowserTabList`). What sites see of the device is told in Identity
   only. */
import { useState } from 'react'
import {
  ArrowRightLeftIcon, CircleAlertIcon, CompassIcon, KeyRoundIcon, SettingsIcon, SquareArrowOutUpRightIcon,
  UserRoundCogIcon,
} from 'lucide-react'

import { TransferAccountDialog } from '~/features/transfer'
import type { ProfileDetail, ProfileSummary } from '~/shared/api'
import { requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { isPersonaEnabled, isVaultEnabled } from '~/shared/profile-modes'
import { useProfileSummary } from '~/shared/profiles-store'
import { Alert, AlertAction, AlertDescription, AlertTitle } from '~/shared/ui/alert'
import { Button, IconButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { Hint } from '~/shared/ui/hint'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { StartButton } from '~/shared/ui/start-button'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserTabList } from './BrowserTabList'
import { browserOf, browserStanding } from './browser-block'
import type { ProfileView } from './profile-view'

function PrimaryAction({ live, running, onOpen, onStart, onRestart }: {
  live: ProfileSummary
  running: boolean
  onOpen: (view: ProfileView) => void
  onStart?: () => void
  onRestart?: () => void
}) {
  const installed = (live.components ?? []).includes('browser')
  if (live.browserCap === 'noLayer' || (!installed && live.browserCap !== 'onServer')) {
    return (
      <Hint text={t('Open the browser settings to add it to this machine')}>
        <Button size="compact" variant="outline" onClick={() => onOpen('browser')}>
          <CompassIcon aria-hidden />
          <span>{t('Install browser')}</span>
        </Button>
      </Hint>
    )
  }
  if (live.browserCap === 'needsRestart' && running && onRestart) {
    return (
      <Hint text={t('Restart the machine so the browser starts working')}>
        <Button size="compact" variant="outline" onClick={onRestart}>
          <RestartIcon aria-hidden />
          <span>{t('Restart now')}</span>
        </Button>
      </Hint>
    )
  }
  const moving = live.state === 'starting' || live.state === 'stopping'
  if (!running && !moving && live.browserCap !== 'onServer' && onStart) {
    return (
      <Hint text={t('Turn on this profile\'s machine')}>
        <StartButton size="compact" variant="outline" onClick={onStart} />
      </Hint>
    )
  }
  const disabled = !running || moving || live.browserCap === 'onServer'
  return (
    <Hint wrap action={disabled ? undefined : 'browser.show'}
      text={!disabled ? t('This profile\'s own browser, apart from yours')
        : moving ? t('Wait until it finishes starting or stopping') : ''}>
      <Button size="compact" variant="outline" className="disabled:text-muted-foreground" disabled={disabled}
        onClick={() => showInProfileBrowser(live.id)}>
        <SquareArrowOutUpRightIcon aria-hidden />
        <span>{t('Open')}</span>
      </Button>
    </Hint>
  )
}

/** A program in the machine asked for a page while the browser was closed. */
function PageWaits({ live }: { live: ProfileSummary }) {
  const page = live.browserPage
  const show = () => {
    if (live.browserCap !== 'ready' && page) requestProgramPage(live.id, page)
    else showInProfileBrowser(live.id)
  }
  return (
    <Alert variant="warning" data-browser-page-waits>
      <CircleAlertIcon />
      <AlertTitle>{t('A program in the machine asks to open a page')}</AlertTitle>
      {page ? (
        <AlertDescription>
          <span className="truncate font-mono text-xs"><VisibleText text={page} /></span>
        </AlertDescription>
      ) : null}
      <AlertAction>
        <Button size="compact" variant="outline" onClick={show}>
          <SquareArrowOutUpRightIcon aria-hidden />
          <span>{t('Show')}</span>
        </Button>
      </AlertAction>
    </Alert>
  )
}

/** The ways into the browser's other parts: icons, their names on hover. */
function BrowserLinks({ profile, canTransfer, onOpen, onTransfer }: {
  profile: ProfileDetail
  canTransfer: boolean
  onOpen: (view: ProfileView) => void
  onTransfer: () => void
}) {
  return (
    <span className="flex items-center gap-0.5">
      {isVaultEnabled(profile) ? (
        <IconButton size="icon-sm" label={t('Vault')} hint={t('Saved passwords, one-time codes and notes of this profile')}
          onClick={() => onOpen('vault')}>
          <KeyRoundIcon aria-hidden />
        </IconButton>
      ) : null}
      {canTransfer ? (
        <IconButton size="icon-sm" label={t('Session transfer')} hint={t('Bring a signed-in site from your own browser into this one')}
          onClick={onTransfer}>
          <ArrowRightLeftIcon aria-hidden />
        </IconButton>
      ) : null}
      {isPersonaEnabled(profile) ? (
        <IconButton size="icon-sm" label={t('Identity')} hint={t('The device name, language and time zone this machine shows')}
          onClick={() => onOpen('device')}>
          <UserRoundCogIcon aria-hidden />
        </IconButton>
      ) : null}
      <IconButton size="icon-sm" label={t('Browser settings')} hint={t('Data, fingerprint and add-ons')}
        onClick={() => onOpen('browser')}>
        <SettingsIcon aria-hidden />
      </IconButton>
    </span>
  )
}

export function ControlHubBrowserSection({
  profile, running, onOpen, onStart, onRestart, onOpenTransfer, onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  /** Its machine runs. */
  running: boolean
  onOpen: (view: ProfileView) => void
  /** Starts the machine (the same as the top bar's «Start»). */
  onStart?: () => void
  onRestart?: () => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
}) {
  const [transferOpen, setTransferOpen] = useState(false)
  // The list's row: the browser's state moves there without the details reloading.
  const row = useProfileSummary(profile.id)
  const live: ProfileSummary = row ? { ...profile, ...row, ...browserOf(row) } : profile
  const canTransfer = (live.components ?? []).includes('browser') && live.browserCap !== 'onServer'
  const standing = browserStanding(live, running)
  const tabs = running && live.browserOpen ? live.browserTabs ?? 0 : 0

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
      <SettingsSection data-control-hub-browser aria-label={t('Browser')} title={t('Browser')}>
        <div className="flex flex-col gap-3 px-4 py-3.5">
          <div className="flex min-h-7 flex-wrap items-center gap-x-2.5 gap-y-1.5">
            <span data-browser-state className="flex min-w-0 items-center gap-1.5 text-xs font-medium text-foreground">
              <Dot size="sm" tone={standing.tone} aria-hidden />
              <span className="truncate">{standing.word}</span>
            </span>
            <span className="flex-1" />
            <BrowserLinks profile={profile} canTransfer={canTransfer} onOpen={onOpen} onTransfer={() => setTransferOpen(true)} />
            <span aria-hidden className="mx-1 h-4 w-px bg-border" />
            <PrimaryAction live={live} running={running} onOpen={onOpen} onStart={onStart} onRestart={onRestart} />
          </div>
          {running && live.browserWaiting ? <PageWaits live={live} /> : null}
        </div>
        {tabs > 0 ? <BrowserTabList id={profile.id} revision={tabs} /> : null}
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
