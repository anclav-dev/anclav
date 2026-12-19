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

import { downloadLine } from '~/features/image'
import { runInTerminal } from '~/features/terminal'
import { TransferAccountDialog } from '~/features/transfer'
import type { ProfileDetail, ProfileSummary } from '~/shared/api'
import { requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { useDirectBrowserInstall } from '~/shared/direct-browser-setup'
import { t, tn } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { isPersonaEnabled, isVaultEnabled } from '~/shared/profile-modes'
import { useProfileSummary } from '~/shared/profiles-store'
import { STORAGE_KEYS } from '~/shared/storage'
import { Alert, AlertAction, AlertDescription, AlertTitle } from '~/shared/ui/alert'
import { Button, IconButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Dot } from '~/shared/ui/dot'
import { FailureNote } from '~/shared/ui/failure-note'
import { Hint } from '~/shared/ui/hint'
import { Progress } from '~/shared/ui/progress'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserTabList } from './BrowserTabList'
import { browserOf, browserStanding } from './browser-block'
import { ControlHubSection } from './ControlHubSection'
import type { ProfileView } from './profile-view'
import { openImageSettings, useBrowserOneClickInstall, type BrowserOneClickState } from './useBrowserOneClickInstall'

function PrimaryAction({ live, running, oneClick, vpsInstall, onStart, onRestart }: {
  live: ProfileSummary
  running: boolean
  oneClick: BrowserOneClickState
  vpsInstall: { installing: boolean; install: () => void }
  onStart?: () => void
  onRestart?: () => void
}) {
  if (oneClick.runningDownload) {
    if (oneClick.runningDownload.step === 'download') {
      return (
        <Button size="compact" variant="outline" onClick={oneClick.cancelDownload}>
          <span>{t('Cancel')}</span>
        </Button>
      )
    }
    return (
      <Button size="compact" variant="outline" disabled>
        <Spinner />
        <span>{t('Installing…')}</span>
      </Button>
    )
  }
  const installed = (live.components ?? []).includes('browser')
  if (oneClick.directHostNeedsSetup && running) {
    return (
      <Button size="compact" variant="outline" disabled={vpsInstall.installing} onClick={vpsInstall.install}>
        {vpsInstall.installing ? <Spinner /> : <CompassIcon aria-hidden />}
        <span>{vpsInstall.installing ? t('Installing browser…') : t('Install browser')}</span>
      </Button>
    )
  }
  if (!oneClick.directHostNeedsSetup && (live.browserCap === 'noLayer' || (!installed && live.browserCap !== 'onServer'))) {
    return (
      <Button size="compact" variant="outline" disabled={oneClick.busy} onClick={oneClick.install}>
        {oneClick.busy ? <Spinner /> : <CompassIcon aria-hidden />}
        <span>{t('Install browser')}</span>
      </Button>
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

/** Direct VPS browser setup error shown under the main row when an install fails. */
function DirectHostSetupNote({ error, retry }: { error: unknown; retry: () => void }) {
  if (!error) return null
  return <FailureNote error={error} showDetail wayOut={{ label: t('Retry'), run: retry }} />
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

function browserCollapsedSummary(
  standingWord: string,
  tabs: number,
  runningDl: BrowserOneClickState['runningDownload'],
  waiting: boolean,
): string {
  if (runningDl) return downloadLine(runningDl)
  const parts = [standingWord]
  if (tabs > 0) parts.push(tn(tabs, { one: '{n} tab', other: '{n} tabs' }))
  else if (waiting) parts.push(t('Page waiting'))
  return parts.join(' · ')
}

function BrowserNotices({
  live,
  running,
  oneClick,
  vpsInstall,
}: {
  live: ProfileSummary
  running: boolean
  oneClick: BrowserOneClickState
  vpsInstall: { error: unknown; install: () => void }
}) {
  const runningDl = oneClick.runningDownload
  const dlFraction = runningDl?.step === 'download' && runningDl.total > 0 ? runningDl.done / runningDl.total : null
  return (
    <>
      {runningDl ? (
        <div className="flex flex-col gap-1.5">
          <span className="text-xs text-muted-foreground">{downloadLine(runningDl)}</span>
          <Progress value={dlFraction} label={t('VM runtime download')} />
        </div>
      ) : null}
      {oneClick.downloadFailure ? (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <FailureNote error={oneClick.downloadFailure} wayOut={{ label: t('Retry'), run: oneClick.install }} />
          <Button size="xs" variant="outline" onClick={openImageSettings}>
            {t('Open Settings → Machines')}
          </Button>
        </div>
      ) : null}
      {oneClick.upToDateWithoutBrowser ? (
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
          <span>{t('The installed VM runtime does not include the Browser component. Download or import a VM runtime with the Browser component in Settings.')}</span>
          <Button size="xs" variant="outline" onClick={openImageSettings}>
            {t('Open Settings → Machines')}
          </Button>
        </div>
      ) : null}
      {oneClick.directHostNeedsSetup ? <DirectHostSetupNote error={vpsInstall.error} retry={vpsInstall.install} /> : null}
      {running && live.browserWaiting ? <PageWaits live={live} /> : null}
    </>
  )
}

export function ControlHubBrowserSection({
  profile, running, onChange, onOpen, onStart, onRestart, onOpenTransfer, onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  /** Its machine runs. */
  running: boolean
  onChange?: (next: ProfileDetail) => void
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
  const installed = (live.components ?? []).includes('browser')
  const isDirectHost = live.runtimeMode === 'direct_host'
  const oneClick = useBrowserOneClickInstall({
    profileId: live.id,
    installed,
    browserCap: live.browserCap,
    running,
    canRestart: Boolean(onRestart),
    isDirectHost,
    onChange,
  })
  const vpsInstall = useDirectBrowserInstall(live.id, runInTerminal)
  const canTransfer = installed && live.browserCap !== 'onServer'
  const standing = browserStanding(live, running)
  const tabs = running && live.browserOpen ? live.browserTabs ?? 0 : 0
  const collapsedSummary = browserCollapsedSummary(
    standing.word, tabs, oneClick.runningDownload, running && Boolean(live.browserWaiting),
  )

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
      <ControlHubSection
        data-control-hub-browser
        title={t('Browser')}
        storageKey={STORAGE_KEYS.profileBrowserCollapsed}
        grouped
        summary={collapsedSummary}
      >
        <div className="flex flex-col gap-3 px-4 py-3.5">
          <div className="flex min-h-7 flex-wrap items-center gap-x-2.5 gap-y-1.5">
            <span data-browser-state className="flex min-w-0 items-center gap-1.5 text-xs font-medium text-foreground">
              <Dot size="sm" tone={standing.tone} aria-hidden />
              <span className="truncate">{standing.word}</span>
            </span>
            <span className="flex-1" />
            <BrowserLinks profile={profile} canTransfer={canTransfer} onOpen={onOpen} onTransfer={() => setTransferOpen(true)} />
            <span aria-hidden className="mx-1 h-4 w-px bg-border" />
            <PrimaryAction
              live={live}
              running={running}
              oneClick={oneClick}
              vpsInstall={vpsInstall}
              onStart={onStart}
              onRestart={onRestart}
            />
          </div>
          <BrowserNotices live={live} running={running} oneClick={oneClick} vpsInstall={vpsInstall} />
        </div>
        {tabs > 0 ? <BrowserTabList id={profile.id} revision={tabs} /> : null}
      </ControlHubSection>

      <ConfirmDialog
        open={oneClick.askRestart}
        title={t('Restart the machine now?')}
        action={t('Restart now')}
        cancel={t('Later')}
        onClose={oneClick.closeRestart}
        onConfirm={() => { oneClick.closeRestart(); onRestart?.() }}
      >
        {t('The machine gets the browser when it starts again.')}
      </ConfirmDialog>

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
