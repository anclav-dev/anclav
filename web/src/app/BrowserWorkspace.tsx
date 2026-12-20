/* Full 100% `Browser` workspace mode (`app/BrowserWorkspace.tsx`):
   - Fills 100% of the profile workspace below `ProfileTopBar` (and above
     `TerminalDrawer` when open).
   - Pre-flights `summary.browserCap` BEFORE mounting `BrowserPane` / calling
     `api.browserOpen`, rendering a clean actionable card for `notInstalled`,
     `noLayer` (local/KVM 1-click install or Direct VPS setup), `needsRestart`,
     and `onServer` instead of crashing into «The browser didn't start».
   - Reuses `BrowserPane` (preserving `BrowserVaultPopover`, guest window
     switching, pop-out to standalone window, and `url`/`requestSeq` navigation).
   - Its bar ends with the window controls (`HeaderControls`): «–» goes back
     to `Control Hub` keeping the guest browser running, so returning is
     instant; «✕» closes it at once — its tabs come back at its next start
     (the profile's «Restore session», on by default) — and asks first only
     when that setting is off (`useBrowserClose`). Only «✕» or a machine stop
     ends it. */
import { Suspense, useEffect, useRef, useState } from 'react'
import { CloudDownloadIcon, CompassIcon, HardDriveIcon, ServerIcon } from 'lucide-react'

import { BrowserPane, useBrowserClose } from '~/features/browser'
import { downloadLine } from '~/features/image'
import { openImageSettings, useBrowserOneClickInstall, useEndingGuard, useMachine } from '~/features/profile'
import { runInTerminal } from '~/features/terminal'
import { api, type BrowserCap } from '~/shared/api'
import { showInBrowserWindow } from '~/shared/browser-pages'
import { useDirectBrowserInstall } from '~/shared/direct-browser-setup'
import { t } from '~/shared/i18n'
import { effectiveStopReason, stateWord } from '~/shared/profile-words'
import { useProfileSummary } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '~/shared/ui/empty'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { HeaderControls } from '~/shared/ui/header-controls'
import { FullText } from '~/shared/ui/hint'
import { Progress } from '~/shared/ui/progress'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { BrowserCanvasSkeleton } from '~/shared/ui/surface-skeletons'
import { isWindowsDesktop } from '~/shared/win-bridge'

import { profileHash } from './tabs'
import type { BrowserNavState } from './workspace-mode-model'
import { closeBrowser, workspaces } from './workspace-mode-store'

const noop = () => {}

type BlockedCap = Exclude<BrowserCap, 'ready'>

function isBlockedCap(cap: BrowserCap | undefined): cap is BlockedCap {
  return cap === 'onServer' || cap === 'notInstalled' || cap === 'noLayer' || cap === 'needsRestart'
}

function BrowserInstallPreflight({
  profileId,
  browserCap,
  installed,
  running,
  isDirectHost,
  onRestart,
}: {
  profileId: string
  browserCap: 'notInstalled' | 'noLayer'
  installed: boolean
  running: boolean
  isDirectHost: boolean
  onRestart: () => void
}) {
  const oneClick = useBrowserOneClickInstall({
    profileId,
    installed,
    browserCap,
    running,
    canRestart: true,
    isDirectHost,
  })
  const runningDl = oneClick.runningDownload
  const dlFraction = runningDl?.step === 'download' && runningDl.total > 0 ? runningDl.done / runningDl.total : null
  const isNoLayer = browserCap === 'noLayer'

  return (
    <>
      <Empty size="compact" data-browser-preflight={browserCap} className="animate-fade-in motion-reduce:animate-none">
        <EmptyHeader>
          <EmptyMedia variant="icon">{isNoLayer ? <HardDriveIcon /> : <CompassIcon />}</EmptyMedia>
          <EmptyTitle>{isNoLayer ? t('Needs Browser component') : t('The browser is not installed')}</EmptyTitle>
          <EmptyDescription>
            {isNoLayer
              ? t('The installed VM runtime does not include the Browser component. Download or import a VM runtime with the Browser component in Settings.')
              : t('Browser in the machine’s network, with its own fingerprint: nothing leaks from this computer')}
          </EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          {runningDl ? (
            <div className="flex w-full max-w-xs flex-col items-center gap-2">
              <span className="text-xs text-muted-foreground">{downloadLine(runningDl)}</span>
              <Progress value={dlFraction} label={t('VM runtime download')} />
              {runningDl.step === 'download' ? (
                <Button size="compact" variant="outline" onClick={oneClick.cancelDownload}>{t('Cancel')}</Button>
              ) : null}
            </div>
          ) : (
            <div className="flex flex-col items-center gap-2">
              {oneClick.downloadFailure ? (
                <FailureNote error={oneClick.downloadFailure} wayOut={{ label: t('Retry'), run: oneClick.install }} />
              ) : null}
              <div className="flex flex-wrap items-center justify-center gap-2">
                <Button disabled={oneClick.busy} onClick={oneClick.install}>
                  {oneClick.busy ? <Spinner /> : isNoLayer ? <CloudDownloadIcon aria-hidden /> : <CompassIcon aria-hidden />}
                  <span>{t('Install browser')}</span>
                </Button>
                {isNoLayer ? (
                  <Button variant="outline" onClick={openImageSettings}>
                    <span>{t('Open Settings → Machines')}</span>
                  </Button>
                ) : null}
              </div>
            </div>
          )}
        </EmptyContent>
      </Empty>
      <ConfirmDialog
        open={oneClick.askRestart}
        title={t('Restart the machine now?')}
        action={t('Restart now')}
        cancel={t('Later')}
        onClose={oneClick.closeRestart}
        onConfirm={() => { oneClick.closeRestart(); onRestart() }}
      >
        {t('The machine gets the browser when it starts again.')}
      </ConfirmDialog>
    </>
  )
}

function DirectHostBrowserPreflight({
  profileId,
  running,
  onOpenSettings,
}: {
  profileId: string
  running: boolean
  onOpenSettings: () => void
}) {
  const vps = useDirectBrowserInstall(profileId, runInTerminal)

  return (
    <Empty size="compact" data-browser-preflight="noLayer-direct" className="animate-fade-in motion-reduce:animate-none">
      <EmptyHeader>
        <EmptyMedia variant="icon"><CompassIcon /></EmptyMedia>
        <EmptyTitle>{t('Browser setup required on this VPS')}</EmptyTitle>
        <EmptyDescription>
          {t('Installs the isolated browser and its components on this VPS.')}
        </EmptyDescription>
      </EmptyHeader>
      <EmptyContent>
        <div className="flex flex-col items-center gap-3">
          {vps.error ? <FailureNote error={vps.error} showDetail wayOut={{ label: t('Retry'), run: vps.install }} /> : null}
          <div className="flex flex-wrap items-center justify-center gap-2">
            {!running ? (
              <StartButton onClick={() => { startMachineWithCheck(profileId).catch(showError) }} />
            ) : (
              <Button disabled={vps.installing} onClick={vps.install}>
                {vps.installing ? <Spinner /> : <CompassIcon aria-hidden />}
                <span>{vps.installing ? t('Installing browser…') : t('Install browser')}</span>
              </Button>
            )}
            <Button variant="outline" onClick={onOpenSettings}>
              <span>{t('Browser settings')}</span>
            </Button>
          </div>
        </div>
      </EmptyContent>
    </Empty>
  )
}

function BrowserPreflight({
  profileId,
  browserCap,
  installed,
  running,
  isDirectHost,
  onRestart,
  onOpenSettings,
}: {
  profileId: string
  browserCap: BlockedCap
  installed: boolean
  running: boolean
  isDirectHost: boolean
  onRestart: () => void
  onOpenSettings: () => void
}) {
  if (browserCap === 'onServer') {
    return (
      <Empty size="compact" data-browser-preflight="onServer" className="animate-fade-in motion-reduce:animate-none">
        <EmptyHeader>
          <EmptyMedia variant="icon"><ServerIcon /></EmptyMedia>
          <EmptyTitle>{t('Browser is not available on a server')}</EmptyTitle>
          <EmptyDescription>{t('Profiles on a remote server do not have a local browser window.')}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    )
  }

  if (browserCap === 'needsRestart') {
    return (
      <Empty size="compact" data-browser-preflight="needsRestart" className="animate-fade-in motion-reduce:animate-none">
        <EmptyHeader>
          <EmptyMedia variant="icon"><RestartIcon /></EmptyMedia>
          <EmptyTitle>{t('Restart to enable')}</EmptyTitle>
          <EmptyDescription>{t('Restart the machine so the browser starts working')}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button onClick={onRestart}>
            <RestartIcon aria-hidden />
            <span>{t('Restart now')}</span>
          </Button>
        </EmptyContent>
      </Empty>
    )
  }

  if (browserCap === 'noLayer' && isDirectHost) {
    return (
      <DirectHostBrowserPreflight
        profileId={profileId}
        running={running}
        onOpenSettings={onOpenSettings}
      />
    )
  }

  return (
    <BrowserInstallPreflight
      profileId={profileId}
      browserCap={browserCap}
      installed={installed}
      running={running}
      isDirectHost={isDirectHost}
      onRestart={onRestart}
    />
  )
}

export function BrowserWorkspace({ profile, browser, onRestart }: {
  profile: string
  browser: BrowserNavState
  onRestart?: () => void
}) {
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const summary = useProfileSummary(profile)
  const state = summary?.state
  const browserCap = summary?.browserCap
  const machine = useMachine(profile, state ?? 'stopped')
  const guard = useEndingGuard(profile, machine.act, machine.restart)
  const restart = onRestart ?? guard.restart
  // The profile's name is in the top bar right above: the bar says only what it is.
  const title = t('Browser')
  const stopped = state === 'stopped' || state === 'failed'
  const transitioning = state === 'stopping' || state === 'starting'
  const preflightFirst = browserCap === 'onServer' || browserCap === 'notInstalled' || browserCap === 'noLayer'
  const needsRestart = !stopped && !transitioning && browserCap === 'needsRestart'
  const blockedCap = preflightFirst || needsRestart ? (isBlockedCap(browserCap) ? browserCap : null) : null
  const stoppedText = state === 'failed' || (state === 'stopped' && effectiveStopReason(summary))
    ? stateWord(state, summary)
    : t('Machine is stopped')
  const hiddenNotifiedRef = useRef(false)
  useEffect(() => {
    hiddenNotifiedRef.current = false
    return () => {
      if (!hiddenNotifiedRef.current) {
        hiddenNotifiedRef.current = true
        void api.browserEmbeddedHidden(profile).catch(() => {})
      }
    }
  }, [profile])
  const hide = () => {
    hiddenNotifiedRef.current = true
    void api.browserEmbeddedHidden(profile).catch(() => {})
    workspaces.showHub(profile)
  }
  const openBrowserSettings = () => {
    workspaces.showHub(profile)
    window.location.hash = profileHash(profile, 'browser')
  }
  const closing = useBrowserClose({
    profileId: profile,
    close: () => {
      hiddenNotifiedRef.current = true
      closeBrowser(profile)
    },
  })
  const showTools = !stopped && !transitioning && blockedCap === null
  return (
    <section
      aria-label={title}
      data-browser-workspace
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background animate-enter motion-reduce:animate-none"
    >
      <div
        data-browser-workspace-bar
        className="flex h-8.5 shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-background px-3"
      >
        <div className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <CompassIcon aria-hidden className="size-3.5 shrink-0" />
          <FullText text={title} className="font-medium text-foreground" />
        </div>
        <HeaderControls
          hintSide="bottom"
          divided={showTools}
          minimize={{ onMinimize: hide, label: t('Hide browser (keeps running)'), action: 'browser.show' }}
          closeLabel={t('Close browser')}
          closeHint={t('Quit this browser')}
          onClose={closing.request}
        >
          <div ref={setToolbar} className="flex items-center gap-1" />
        </HeaderControls>
      </div>
      {blockedCap ? (
        <BrowserPreflight
          profileId={profile}
          browserCap={blockedCap}
          installed={Boolean(summary?.components?.includes('browser'))}
          running={state === 'running'}
          isDirectHost={summary?.runtimeMode === 'direct_host'}
          onRestart={restart}
          onOpenSettings={openBrowserSettings}
        />
      ) : stopped ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2.5 px-6 text-center">
          <CompassIcon aria-hidden className="size-5 text-muted-foreground" />
          <p className="text-xs text-muted-foreground">{stoppedText}</p>
          <StartButton size="xs" variant="outline" onClick={() => { startMachineWithCheck(profile).catch(showError) }} />
        </div>
      ) : transitioning ? (
        <BrowserCanvasSkeleton label={t('Starting the browser')} />
      ) : (
        <Suspense fallback={<BrowserCanvasSkeleton label={t('Starting the browser')} />}>
          <BrowserPane
            key={profile}
            profileId={profile}
            title={title}
            url={browser.url}
            requestSeq={browser.requestSeq}
            controls={{ focused: true, onFocus: noop, toolbar }}
            onPopOut={isWindowsDesktop() ? undefined : () => showInBrowserWindow(profile)}
          />
        </Suspense>
      )}
      {closing.dialog}
      {guard.dialog}
    </section>
  )
}
