/* Unified 44 px draggable top bar for an active profile (`h-(--workspace-topbar-height)`):
   ● name ⋯ · US · 2.8 GB · ⎓ 4 ports … [⚙ | Explorer | Terminal | Browser] … [Connect app]
   - Left: the live status dot and the profile name as one target, like a
     site's logo: a click goes to the profile's main page whatever pane is
     open (double-click to rename); the `⋯` menu right after it,
     then the exit as its short country code, live RAM when running and
     the forwarded ports — none of them outlined, a background only on hover,
     each opening a popover with a button to its settings section.
   - Center group: ⚙ (full profile settings) separated by a hair divider from
     Explorer | Terminal ⌃~ | Browser, sitting a third into the free space
     (spacers 1 : 2, both draggable), keeping ⚙ clear of Windows caption buttons.
   - Right: the brand-orange primary action. */
import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { ServerIcon } from 'lucide-react'

import {
  BrowserUpdateDialog, isBrowserOnlyProfile, useEndingGuard, useMachine, type ProfileView,
} from '~/features/profile'
import { api, type ExitAddress, type Use } from '~/shared/api'
import { requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { actionFor, isMacPlatform } from '~/shared/lib/keybindings'
import { hasOpenModal } from '~/shared/lib/modal'
import { useKeybindings } from '~/shared/lib/use-keybindings'
import { useUsage } from '~/shared/lib/use-usage'
import { stateHint, stateTone, stateWord } from '~/shared/profile-words'
import { refreshProfiles, useProfileSummary } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { ProfileAppearancePopover } from '~/shared/ui/profile-appearance-popover'
import { RenameField } from '~/shared/ui/rename-field'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  TopBarMenu, TopBarModes, TopBarPrimary, type TopBarProfile,
} from './ProfileTopBarActions'
import { ConnectDialogHost } from './ProfileTopBarEditor'
import { ExitFact } from './TopBarExitFact'
import { MemoryFact } from './TopBarMemoryFact'
import { compactExitLabel } from './topbar-words'
import type { WorkspaceSurface } from './workspace-mode-model'
import { WorkspacePortsChip } from './WorkspacePortsChip'
import { Hint } from '~/shared/ui/hint'

function useExitAddress(
  profileId: string,
  running: boolean,
  exit: TopBarProfile['exit'] | undefined,
  exitDown: string | undefined,
): ExitAddress | null {
  const [found, setFound] = useState<{ id: string; addr: ExitAddress | null } | null>(null)
  useEffect(() => {
    if (!running) return
    let live = true
    api.exitAddress(profileId, false).then(
      addr => { if (live) setFound({ id: profileId, addr }) },
      () => { if (live) setFound({ id: profileId, addr: null }) },
    )
    return () => { live = false }
  }, [profileId, running, exit, exitDown])
  return running && found?.id === profileId ? found.addr : null
}

function useMachineToggleShortcut(toggle: () => void, busy: boolean) {
  const { bindings } = useKeybindings()
  useEffect(() => {
    const mac = isMacPlatform()
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing || hasOpenModal()) return
      const action = actionFor(e, bindings, 'profile', mac)
      if (action === 'machine.toggle' && !busy) { e.preventDefault(); toggle() }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [bindings, toggle, busy])
}

function TopBarStatus({
  profileId, liveProfile, view, exitAddr, use, hostCores, renaming, menu, onNameEl,
  onStartRename, onCommitRename, onCancelRename, onReturnToHub, onOpenSettings,
}: {
  profileId: string
  liveProfile: TopBarProfile | null
  view: ReturnType<typeof useMachine>['view']
  exitAddr: ExitAddress | null
  use: Use | undefined
  /** This computer's logical cores, as the meter tells them. */
  hostCores: number
  renaming: boolean
  /** The `⋯` menu, right after the name. */
  menu: ReactNode
  onNameEl: (el: HTMLElement | null) => void
  onStartRename: () => void
  onCommitRename: (next: string) => void
  onCancelRename: () => void
  onReturnToHub?: () => void
  onOpenSettings?: (view: ProfileView) => void
}) {
  const running = view.shown === 'running'
  return (
    <div data-topbar-status className="flex min-w-0 shrink items-center gap-2 overflow-hidden">
      {liveProfile ? (
        <>
          {renaming ? (
            <>
              <Dot tone={stateTone(view.shown, liveProfile.exitDown, liveProfile.imageOlder)} className="shrink-0" />
              <RenameField
                initial={liveProfile.name}
                label={t('Profile name')}
                blur="commit"
                className="max-w-44"
                onCommit={onCommitRename}
                onCancel={onCancelRename}
              />
            </>
          ) : (
            // Like a site's logo: the dot and the name together are one way
            // home — the profile's main page, whatever pane is open.
            <span className="flex min-w-0 shrink items-center gap-1">
              <Hint
                side="bottom"
                text={t('{state}. Back to the profile\'s home page; double-click to rename', {
                  state: stateHint(view.shown, liveProfile.exitDown, liveProfile.imageOlder, liveProfile),
                })}
              >
                <Button
                  ref={onNameEl}
                  data-profile-name
                  size="xs"
                  variant="ghost"
                  aria-label={t('{name} ({state}): the profile\'s home page', { name: liveProfile.name, state: stateWord(view.shown, liveProfile) })}
                  onClick={onReturnToHub}
                  onDoubleClick={onStartRename}
                  className="min-w-16 max-w-56 shrink gap-2"
                >
                  <Dot tone={stateTone(view.shown, liveProfile.exitDown, liveProfile.imageOlder)} className="shrink-0" />
                  <span className="truncate text-sm font-medium"><VisibleText text={liveProfile.name} /></span>
                </Button>
              </Hint>
              {liveProfile.location === 'server' ? (
                <Hint
                  side="bottom"
                  text={t('Remote server')}
                >
                  <span
                    data-server-badge
                    aria-label={t('Remote server')}
                    className="inline-flex shrink-0 items-center text-muted-foreground"
                  >
                    <ServerIcon aria-hidden className="size-3.5" />
                  </span>
                </Hint>
              ) : null}
            </span>
          )}
          {menu}
          <span data-profile-facts className="flex min-w-0 items-center text-xs text-muted-foreground">
            <ExitFact profile={liveProfile} addr={exitAddr} running={running}
              label={compactExitLabel(liveProfile, exitAddr, running)} onOpenSettings={onOpenSettings} />
            {running && use !== undefined ? (
              <>
                <span aria-hidden className="shrink-0 text-muted-foreground/60 @max-[760px]/topbar:hidden">·</span>
                <MemoryFact profileId={profileId} use={use} hardware={liveProfile.hardware} hostCores={hostCores} onOpenSettings={onOpenSettings} />
              </>
            ) : null}
          </span>
          <WorkspacePortsChip profileId={profileId} onOpenSettings={onOpenSettings} />
        </>
      ) : (
        <div role="status" aria-busy="true" aria-label={t('Loading the profile')} className="flex items-center gap-2">
          <Skeleton shape="round" className="size-2 shrink-0" />
          <Skeleton className="h-3.5 w-24" />
          <Skeleton className="h-3 w-12" />
        </div>
      )}
    </div>
  )
}

export type ProfileTopBarProps = {
  profileId: string
  /** Optional profile snapshot when rendered standalone in tests. */
  profile?: TopBarProfile
  surface?: WorkspaceSurface
  terminalOpen?: boolean
  configuring?: boolean
  rescue?: boolean
  onFiles?: () => void
  onTerminal?: () => void
  onBrowser?: () => void
  onConfigure?: () => void
  onReturnToHub?: () => void
  /** Opens the expanded profile settings at a section (the facts' popovers). */
  onOpenSettings?: (view: ProfileView) => void
  onModules?: () => void
  onCustomizeHub?: () => void
  onDeleted?: () => void
  onCloned?: (id: string) => void
  onOpenProviders?: () => void
}

export function ProfileTopBar({
  profileId, profile: initialProfile, surface = 'hub', terminalOpen = false, configuring = false, rescue = false,
  onFiles, onTerminal, onBrowser, onConfigure, onReturnToHub, onOpenSettings,
  onModules, onCustomizeHub, onDeleted, onCloned, onOpenProviders,
}: ProfileTopBarProps) {
  const summary = useProfileSummary(profileId)
  const p = initialProfile ?? summary
  const machine = useMachine(profileId, p?.state ?? 'stopped')
  const guard = useEndingGuard(profileId, machine.act, machine.restart)
  const { view, act } = machine
  const running = view.shown === 'running'
  const liveProfile = p ? (summary && !initialProfile ? summary : { ...p, state: view.shown }) : null
  const exitAddr = useExitAddress(profileId, running, liveProfile?.exit, liveProfile?.exitDown)
  const usage = useUsage()
  const memUse = usage?.machines[profileId]
  const [renaming, setRenaming] = useState(false)
  const [appearanceOpen, setAppearanceOpen] = useState(false)
  const [connectOpen, setConnectOpen] = useState(false)
  const [askingBrowser, setAskingBrowser] = useState(false)
  const [nameEl, setNameEl] = useState<HTMLElement | null>(null)
  const openConnect = useCallback(() => setConnectOpen(true), [])
  const closeConnect = useCallback(() => setConnectOpen(false), [])

  useMachineToggleShortcut(view.action === 'stop' ? guard.stop : act, view.busy)

  const hasBrowser = liveProfile ? (liveProfile.components?.includes('browser') || liveProfile.browserCap === 'ready') : false
  const browserOnly = isBrowserOnlyProfile(liveProfile)
  const pageWaits = (summary?.browserWaiting ?? liveProfile?.browserWaiting) === true
  const imageOlder = (summary?.imageOlder ?? liveProfile?.imageOlder) === true && running
  const browserPrimary = browserOnly && view.action === 'stop' && !view.restarting && view.shown !== 'stopping'

  const openBrowserNow = () => {
    const cap = summary?.browserCap ?? liveProfile?.browserCap
    const waitingPage = summary?.browserPage ?? liveProfile?.browserPage
    if (cap !== 'ready' && waitingPage) {
      requestProgramPage(profileId, waitingPage)
      return
    }
    if (onBrowser) onBrowser()
    else showInProfileBrowser(profileId)
  }
  const handleBrowser = surface === 'browser'
    ? () => { if (onBrowser) onBrowser(); else onReturnToHub?.() }
    : imageOlder
      ? () => setAskingBrowser(true)
      : openBrowserNow

  const commitRename = (nextName: string) => {
    setRenaming(false)
    if (!liveProfile || !nextName || nextName === liveProfile.name) return
    api.renameProfile(profileId, nextName).then(() => refreshProfiles(), (e: unknown) => showError(e))
  }

  return (
    <>
      <div
        data-profile-topbar
        data-tauri-drag-region
        data-rescue-inset={rescue ? '' : undefined}
        className="@container/topbar flex h-(--workspace-topbar-height) shrink-0 items-center gap-1.5 overflow-hidden border-b border-border/60 px-3"
      >
        <TopBarStatus
          profileId={profileId} liveProfile={liveProfile} view={view} exitAddr={exitAddr}
          use={memUse} hostCores={usage?.cores ?? 0} renaming={renaming} onNameEl={setNameEl}
          onStartRename={() => setRenaming(true)} onCommitRename={commitRename}
          onCancelRename={() => setRenaming(false)} onReturnToHub={onReturnToHub} onOpenSettings={onOpenSettings}
          menu={liveProfile ? (
            <TopBarMenu
              liveProfile={liveProfile} view={view} browserOnly={browserOnly} terminalOpen={terminalOpen}
              onRestart={guard.restart} onStop={guard.stop} onTerminal={onTerminal}
              onRename={() => setRenaming(true)} onEditAppearance={() => setAppearanceOpen(true)}
              onModules={onModules} onCustomizeHub={onCustomizeHub} onDeleted={onDeleted} onCloned={onCloned}
            />
          ) : null}
        />
        {liveProfile ? (
          <>
            <span aria-hidden data-tauri-drag-region className="min-w-0 flex-1" />
            <TopBarModes
              view={view} hasBrowser={hasBrowser} browserOnly={browserOnly} browserPrimary={browserPrimary}
              pageWaits={pageWaits} surface={surface} terminalOpen={terminalOpen}
              configuring={configuring} onConfigure={onConfigure}
              onFiles={onFiles} onBrowser={handleBrowser} onTerminal={onTerminal}
            />
            <span aria-hidden data-tauri-drag-region className="min-w-0 flex-[2]" />
            <TopBarPrimary
              view={view} browserOnly={browserOnly} browserActive={surface === 'browser'} pageWaits={pageWaits}
              onStart={act} onBrowser={handleBrowser} onOpenConnectDialog={openConnect}
            />
            <ProfileAppearancePopover profile={liveProfile} open={appearanceOpen} anchor={nameEl} onOpenChange={setAppearanceOpen} />
          </>
        ) : (
          <>
            <span aria-hidden data-tauri-drag-region className="min-w-0 flex-1" />
            <div aria-hidden className="flex shrink-0 items-center gap-1">
              {onConfigure ? <Skeleton shape="control" className="size-6 shrink-0" /> : null}
              <Skeleton shape="control" className="h-6 w-16 @max-[960px]/topbar:w-6" />
              <Skeleton shape="control" className="h-6 w-16 @max-[960px]/topbar:w-6" />
              <Skeleton shape="control" className="h-6 w-16 @max-[960px]/topbar:w-6" />
            </div>
            <span aria-hidden data-tauri-drag-region className="min-w-0 flex-[2]" />
            <Skeleton shape="control" className="h-6 w-20 shrink-0" />
          </>
        )}
      </div>
      {guard.dialog}
      <ConnectDialogHost
        profileId={profileId}
        open={connectOpen}
        onClose={closeConnect}
        onOpenProviders={onOpenProviders}
      />
      <BrowserUpdateDialog open={askingBrowser} onClose={() => setAskingBrowser(false)} onRestart={guard.restart} onOpen={openBrowserNow} />
    </>
  )
}
