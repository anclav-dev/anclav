/* Slim profile page status/alerts header: renders active alerts & banners
   (server restart, ExitDown / exit pin mismatch, failure note, stale/image
   update restart prompt) plus a quiet 1-line hardware/location subtitle.
   The profile name, status, primary CTA, workspace tools, and unified `⋯` menu
   live in the 40 px `ProfileTopBar` above. */
import { LockIcon, ServerIcon, TriangleAlertIcon, XIcon } from 'lucide-react'

import { CoreError, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useImageUpdate } from '~/shared/image-update-store'
import { autoStopNoticeText, effectiveStopReason, hardwareLine } from '~/shared/profile-words'
import { useProfileSummary } from '~/shared/profiles-store'
import { ServerRestartBanner } from '~/shared/server-restart-banner'
import { useServerRestartForProfile } from '~/shared/server-restarts-store'
import { safeServerAlias } from '~/shared/server-words'
import { sizeWords } from '~/shared/size-words'
import { dismissStopNotice, useStopNoticeDismissed } from '~/shared/stop-notice-store'
import { Alert, AlertAction, AlertTitle } from '~/shared/ui/alert'
import { AnimatedHeight } from '~/shared/ui/animated-height'
import { Badge } from '~/shared/ui/badge'
import { IconButton, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { FailureNote } from '~/shared/ui/failure-note'
import { StartButton } from '~/shared/ui/start-button'
import { VisibleText } from '~/shared/ui/visible-text'

import { ExitStatusNote } from './ProfileExitBanner'
import { LocalImageOfferBanner, ServerPartUpdateBanner } from './ProfileUpdateBanners'
import { RemoteStartingBanner } from './RemoteConnectStatus'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'
import { Hint } from '~/shared/ui/hint'
import { clockText } from '~/shared/format'

type ProfileHeaderProps = {
  profile: ProfileDetail
  onChange?: (p: ProfileDetail) => void
  /** Shows the profile's Network view, where its exit is set. */
  onNetwork?: () => void
  /** Render only active alerts/errors/restarts (zero noise when healthy/idle). */
  alertsOnly?: boolean
  /** Shared machine handle from `ProfilePage` so restarts triggered anywhere update alerts. */
  machine?: ReturnType<typeof useMachine>
  /** Shared ending guard from `ProfilePage` (falls back to an internal guard when omitted). */
  guard?: ReturnType<typeof useEndingGuard>
}

export function ProfileHeader(props: ProfileHeaderProps) {
  if (props.machine && props.guard) {
    return <ProfileHeaderInner {...props} machine={props.machine} guard={props.guard} renderGuardDialog={false} />
  }
  return <ProfileHeaderStandalone {...props} />
}

function ProfileHeaderStandalone(props: ProfileHeaderProps) {
  const machine = useMachine(props.profile.id, props.profile.state)
  const guard = useEndingGuard(props.profile.id, machine.act, machine.restart)
  return (
    <ProfileHeaderInner
      {...props}
      machine={props.machine ?? machine}
      guard={props.guard ?? guard}
      renderGuardDialog={!props.guard}
    />
  )
}

function ProfileHeaderInner({
  profile: p,
  onChange,
  onNetwork,
  alertsOnly = false,
  machine,
  guard,
  renderGuardDialog,
}: ProfileHeaderProps & {
  machine: ReturnType<typeof useMachine>
  guard: ReturnType<typeof useEndingGuard>
  renderGuardDialog: boolean
}) {
  const { view } = machine
  const summary = useProfileSummary(p.id)
  const serverRestart = useServerRestartForProfile(p.id)
  const imageUpdate = useImageUpdate()
  const live = summary ?? p
  const stopReason = view.shown === 'stopped' ? effectiveStopReason(live) : undefined
  const stopNoticeDismissed = useStopNoticeDismissed(p.id)
  const autoStopAlert = Boolean(stopReason && !stopNoticeDismissed)
  const imageOlder = live.imageOlder === true && view.shown === 'running'
  const exitAlert = view.shown === 'running' && Boolean(live.exitDown || live.pinMismatch)
  const failedAlert = p.state === 'failed' && Boolean(p.error)
  const staleAlert = p.stale && !imageOlder
  const serverPartUpdateAlert = p.location === 'server' && Boolean(p.serverPartUpdate)
  const localImageOfferAlert = p.location === 'local' && imageUpdate.state.phase !== 'idle'
  const updateAlert = (p.outdated || imageOlder) && !serverPartUpdateAlert && !localImageOfferAlert
  const remoteStartingAlert = p.location === 'server' && (view.shown === 'starting' || view.restarting)
  const hostFullAlert = p.hostBuildMode === 'full'
  const unreachableAlert = live.reach === 'unreachable' && live.unreachableSince !== undefined
  const hasAlerts = Boolean(
    autoStopAlert || serverRestart || exitAlert || failedAlert || staleAlert || updateAlert
    || serverPartUpdateAlert || localImageOfferAlert || remoteStartingAlert || hostFullAlert || unreachableAlert,
  )

  if (alertsOnly && !hasAlerts) {
    return renderGuardDialog ? guard.dialog : null
  }

  return (
    <header data-profile-alerts className="animate-section-in motion-reduce:animate-none">
      <AnimatedHeight>
        <div className="flex flex-col gap-2">
          <ProfileHeaderMeta
            profile={p}
            alertsOnly={alertsOnly}
            hostFullAlert={hostFullAlert}
            unreachableAlert={unreachableAlert}
            reach={live.reach}
            unreachableSince={live.unreachableSince}
          />
          <ProfileAlertStack
            profile={p}
            live={live}
            view={view}
            autoStopAlert={autoStopAlert}
            stopReason={stopReason}
            remoteStartingAlert={remoteStartingAlert}
            serverPartUpdateAlert={serverPartUpdateAlert}
            localImageOfferAlert={localImageOfferAlert}
            exitAlert={exitAlert}
            serverRestart={serverRestart}
            failedAlert={failedAlert}
            staleAlert={staleAlert}
            updateAlert={updateAlert}
            imageOlder={imageOlder}
            onStart={machine.act}
            onRestart={guard.restart}
            onDirectRestart={machine.restart}
            onChange={onChange}
            onNetwork={onNetwork}
          />
        </div>
      </AnimatedHeight>
      {renderGuardDialog ? guard.dialog : null}
    </header>
  )
}

function ProfileAlertStack({
  profile: p, live, view, autoStopAlert, stopReason, remoteStartingAlert, serverPartUpdateAlert,
  localImageOfferAlert, exitAlert, serverRestart, failedAlert, staleAlert, updateAlert, imageOlder,
  onStart, onRestart, onDirectRestart, onChange, onNetwork,
}: {
  profile: ProfileDetail
  live: ReturnType<typeof useProfileSummary> | ProfileDetail
  view: ReturnType<typeof useMachine>['view']
  autoStopAlert: boolean
  stopReason: ReturnType<typeof effectiveStopReason>
  remoteStartingAlert: boolean
  serverPartUpdateAlert: boolean
  localImageOfferAlert: boolean
  exitAlert: boolean
  serverRestart: ReturnType<typeof useServerRestartForProfile>
  failedAlert: boolean
  staleAlert: boolean
  updateAlert: boolean
  imageOlder: boolean
  onStart: () => void
  onRestart: () => void
  onDirectRestart: () => void
  onChange?: (p: ProfileDetail) => void
  onNetwork?: () => void
}) {
  const rowClass = 'animate-section-in motion-reduce:animate-none'
  const summary = live ?? p
  return (
    <>
      {autoStopAlert && stopReason ? (
        <div className={rowClass}>
          <Alert variant="warning" data-auto-stop-notice>
            <TriangleAlertIcon aria-hidden />
            <AlertTitle>{autoStopNoticeText(stopReason, summary.stopBatteryPercent)}</AlertTitle>
            <AlertAction>
              <StartButton size="xs" variant="outline" busy={view.busy} disabled={view.busy} onClick={onStart} />
              <IconButton
                size="icon-xs"
                label={t('Dismiss notice')}
                hint={t('Hide this notice')}
                onClick={() => dismissStopNotice(p.id)}
              >
                <XIcon aria-hidden />
              </IconButton>
            </AlertAction>
          </Alert>
        </div>
      ) : null}
      {remoteStartingAlert ? <div className={rowClass}><RemoteStartingBanner profileId={p.id} active={remoteStartingAlert} /></div> : null}
      {serverPartUpdateAlert ? (
        <div className={rowClass}>
          <ServerPartUpdateBanner
            profile={p}
            running={view.shown === 'running'}
            busy={remoteStartingAlert || view.restarting || view.busy}
            onRestart={onDirectRestart}
            onUpdated={onChange}
          />
        </div>
      ) : null}
      {localImageOfferAlert ? <div className={rowClass}><LocalImageOfferBanner profile={p} /></div> : null}
      {serverRestart ? <div className={rowClass}><ServerRestartBanner notice={serverRestart} /></div> : null}
      {exitAlert ? (
        <div className={rowClass}>
          <ExitStatusNote
            profile={summary}
            busy={view.busy}
            onChange={onChange ?? (() => {})}
            onNetwork={onNetwork ?? (() => {})}
            onRestart={onRestart}
          />
        </div>
      ) : null}
      {failedAlert && p.error ? <div className={rowClass}><FailureNote error={new CoreError(p.error)} /></div> : null}
      {staleAlert ? (
        <p className="flex flex-wrap items-center gap-x-2 text-xs text-warning-foreground animate-section-in motion-reduce:animate-none">
          <span>{t('Changed since it started: stop and start to apply.')}</span>
          <InlineButton disabled={view.busy} onClick={onRestart}>{t('Restart now')}</InlineButton>
        </p>
      ) : null}
      {updateAlert ? <div className={rowClass}><UpdateNote newImage={imageOlder} busy={view.busy} onRestart={onRestart} /></div> : null}
    </>
  )
}

/** Hardware/location metadata line (or critical status badges in `alertsOnly` mode). */
function ProfileHeaderMeta({
  profile: p, alertsOnly, hostFullAlert, unreachableAlert, reach, unreachableSince,
}: {
  profile: ProfileDetail
  alertsOnly: boolean
  hostFullAlert: boolean
  unreachableAlert: boolean
  reach?: 'connected' | 'unreachable'
  unreachableSince?: number
}) {
  if (!alertsOnly) {
    return (
      <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground tabular-nums">
        <Hint align="start" text={t('User and name inside the machine, its processor, memory and disk')}>
          <p className="min-w-0 truncate">
            <span className="font-mono text-foreground/80">
              <VisibleText text={`${p.device.user}@${p.device.hostname}`} />
            </span>
            {' · '}
            {hardwareLine(p.hardware)}
            {' · '}
            {t('{size} disk', { size: sizeWords(p.resources.diskMib) })}
          </p>
        </Hint>
        {p.encrypted ? (
          <Hint text={t('Its files are encrypted; the key stays on this computer')}>
            <Badge variant="quiet" className="gap-1 text-2xs sm:text-2xs">
              <LockIcon aria-hidden className="size-3" />
              {t('Encrypted')}
            </Badge>
          </Hint>
        ) : null}
        <ServerStatusBadges
          location={p.location}
          serverName={p.serverName}
          reach={reach}
          unreachableSince={unreachableSince}
          hostBuildMode={p.hostBuildMode}
        />
      </div>
    )
  }
  if (!hostFullAlert && !unreachableAlert) return null
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs">
      {hostFullAlert ? (
        <Hint text={t('What agents run on this computer has full access to it')}>
          <Badge variant="warning" className="gap-1.5">
            <Dot tone="attention" />
            {t('Computer bridge: unrestricted')}
          </Badge>
        </Hint>
      ) : null}
      {unreachableAlert ? <ReachBadge reach={reach} unreachableSince={unreachableSince} /> : null}
    </div>
  )
}

/** Server location (`On <server>`), reach, and Full host-bridge status badges. */
function ServerStatusBadges({ location, serverName, reach, unreachableSince, hostBuildMode }: {
  location: ProfileDetail['location']
  serverName?: string
  reach?: 'connected' | 'unreachable'
  unreachableSince?: number
  hostBuildMode: ProfileDetail['hostBuildMode']
}) {
  return (
    <>
      {hostBuildMode === 'full' ? (
        <Hint text={t('What agents run on this computer has full access to it')}>
          <Badge variant="warning" className="gap-1.5">
            <Dot tone="attention" />
            {t('Computer bridge: unrestricted')}
          </Badge>
        </Hint>
      ) : null}
      {location === 'server' && safeServerAlias(serverName) ? (
        <Hint text={t('This machine runs on your server, not on this computer')}>
        <Badge variant="quiet" className="gap-1.5 text-muted-foreground">
          <ServerIcon aria-hidden className="size-3" />
          <VisibleText text={t('On {server}', { server: safeServerAlias(serverName)! })} />
        </Badge>
        </Hint>
      ) : null}
      <ReachBadge reach={reach} unreachableSince={unreachableSince} />
    </>
  )
}

/** Whether a running machine on a server is reached right now (ADR 0019). */
function ReachBadge({ reach, unreachableSince }: { reach?: 'connected' | 'unreachable'; unreachableSince?: number }) {
  if (reach === 'unreachable' && unreachableSince !== undefined) {
    return (
      <Badge variant="quiet" className="gap-1.5">
        <Dot tone="attention" />
        {t('Server not reachable since {time}: the machine keeps running', {
          time: clockText(unreachableSince * 1000),
        })}
      </Badge>
    )
  }
  if (reach === 'connected') {
    return (
      <Hint text={t('anclav reaches the server this machine runs on')}>
        <Badge variant="quiet" className="gap-1.5">
          <Dot tone="ok" />
          {t('Connected')}
        </Badge>
      </Hint>
    )
  }
  return null
}

/** One line for what a restart brings: a newer image than the machine runs
 *  (the older version of anclav that started it is told by the same line). */
function UpdateNote({ newImage, busy, onRestart }: { newImage: boolean; busy: boolean; onRestart: () => void }) {
  return (
    <p className="flex flex-wrap items-center gap-x-2 text-xs text-warning-foreground">
      {newImage ? t('A machine update is available.') : t('Started by an older version of anclav.')}
      <Hint wrap text={newImage ? t('Restart to run the newer machine version') : t('Restart under this version of anclav')}>
        <InlineButton disabled={busy} onClick={onRestart}>
          {t('Restart now')}
        </InlineButton>
      </Hint>
    </p>
  )
}
