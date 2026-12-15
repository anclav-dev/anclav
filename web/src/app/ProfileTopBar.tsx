/* Unified 40 px draggable top bar for an active profile (`h-(--workspace-topbar-height)`):
   - Left: live status dot, profile name (click to return to Control Hub when in
     Files/Browser; double-click to rename), compact exit/flag, live RAM when
     running, and active forwarded ports chip.
   - Right: `TopBarActions` (Files, Browser, Terminal ⌃~, Configure, brand-orange
     Primary CTA, and unified `⋯` menu) — zero background tab pills clutter. */
import { useCallback, useEffect, useState } from 'react'

import {
  BrowserUpdateDialog, flagOf, isBrowserOnlyProfile, useEndingGuard, useMachine,
} from '~/features/profile'
import { api, type ExitAddress } from '~/shared/api'
import { requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { actionFor, isMacPlatform } from '~/shared/lib/keybindings'
import { useKeybindings } from '~/shared/lib/use-keybindings'
import { useUsage } from '~/shared/lib/use-usage'
import { bytesWord, countryName, exitLabel, STATE_WORD, stateTone } from '~/shared/profile-words'
import { refreshProfiles, useProfileSummary } from '~/shared/profiles-store'
import { InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { ProfileAppearancePopover } from '~/shared/ui/profile-appearance-popover'
import { RenameField } from '~/shared/ui/rename-field'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { TopBarActions, type TopBarProfile } from './ProfileTopBarActions'
import { ConnectDialogHost } from './ProfileTopBarEditor'
import type { WorkspaceSurface } from './workspace-mode-model'
import { WorkspacePortsChip } from './WorkspacePortsChip'

function compactExitLabel(
  profile: Pick<TopBarProfile, 'exit' | 'runtimeMode' | 'serverName'>,
  addr: ExitAddress | null,
  running: boolean,
): string {
  if (profile.runtimeMode === 'direct_host') {
    if (running && addr?.country) {
      const flag = flagOf(addr.country)
      const region = countryName(addr.country)
      return flag ? `${flag} ${region}` : region
    }
    return profile.serverName ?? t('Direct VPS')
  }
  if (profile.exit === 'none') return exitLabel('none')
  if (running && addr?.country) {
    const flag = flagOf(addr.country)
    if (profile.exit === 'tor') return flag ? `${flag} ${exitLabel('tor')}` : exitLabel('tor')
    const region = countryName(addr.country)
    return flag ? `${flag} ${region}` : region
  }
  return exitLabel(profile.exit)
}

function useExitAddress(profileId: string, running: boolean): ExitAddress | null {
  const [found, setFound] = useState<{ id: string; addr: ExitAddress | null } | null>(null)
  useEffect(() => {
    if (!running) return
    let live = true
    api.exitAddress(profileId, false).then(
      addr => { if (live) setFound({ id: profileId, addr }) },
      () => { if (live) setFound({ id: profileId, addr: null }) },
    )
    return () => { live = false }
  }, [profileId, running])
  return running && found?.id === profileId ? found.addr : null
}

function useMachineToggleShortcut(toggle: () => void, busy: boolean) {
  const { bindings } = useKeybindings()
  useEffect(() => {
    const mac = isMacPlatform()
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return
      const action = actionFor(e, bindings, 'profile', mac)
      if (action === 'machine.toggle' && !busy) { e.preventDefault(); toggle() }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [bindings, toggle, busy])
}

function TopBarStatus({
  profileId, liveProfile, view, exitAddr, ramBytes, renaming, surface, onNameEl,
  onStartRename, onCommitRename, onCancelRename, onReturnToHub,
}: {
  profileId: string
  liveProfile: TopBarProfile | null
  view: ReturnType<typeof useMachine>['view']
  exitAddr: ExitAddress | null
  ramBytes: number | undefined
  renaming: boolean
  surface: WorkspaceSurface
  onNameEl: (el: HTMLElement | null) => void
  onStartRename: () => void
  onCommitRename: (next: string) => void
  onCancelRename: () => void
  onReturnToHub?: () => void
}) {
  const running = view.shown === 'running'
  const canReturn = surface !== 'hub' && Boolean(onReturnToHub)
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">
      {liveProfile ? (
        <>
          <Dot
            tone={stateTone(view.shown, liveProfile.exitDown, liveProfile.imageOlder)}
            aria-label={STATE_WORD[view.shown]}
            role="img"
            className="shrink-0"
          />
          {renaming ? (
            <RenameField
              initial={liveProfile.name}
              label={t('Profile name')}
              blur="commit"
              className="max-w-44"
              onCommit={onCommitRename}
              onCancel={onCancelRename}
            />
          ) : canReturn ? (
            <InlineButton
              ref={onNameEl}
              data-profile-name
              title={t('Back to hub')}
              onClick={onReturnToHub}
              onDoubleClick={onStartRename}
              className="min-w-16 max-w-48 truncate text-sm font-medium"
            >
              <span className="truncate"><VisibleText text={liveProfile.name} /></span>
            </InlineButton>
          ) : (
            <span
              ref={onNameEl}
              data-profile-name
              onDoubleClick={onStartRename}
              className="min-w-16 max-w-48 truncate text-sm font-medium text-foreground"
            >
              <VisibleText text={liveProfile.name} />
            </span>
          )}
          <span aria-hidden className="shrink-0 text-xs text-muted-foreground/60 @max-[680px]/topbar:hidden">·</span>
          <span data-profile-exit className="min-w-0 truncate text-xs text-muted-foreground @max-[680px]/topbar:hidden">
            <VisibleText text={compactExitLabel(liveProfile, exitAddr, running)} />
          </span>
          {running && ramBytes !== undefined ? (
            <>
              <span aria-hidden className="shrink-0 text-xs text-muted-foreground/60 @max-[760px]/topbar:hidden">·</span>
              <span data-profile-ram className="shrink-0 text-xs text-muted-foreground tabular-nums @max-[760px]/topbar:hidden">
                {bytesWord(ramBytes)}
              </span>
            </>
          ) : null}
          <WorkspacePortsChip profileId={profileId} />
        </>
      ) : (
        <Skeleton className="h-4 w-32" />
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
  onModules?: () => void
  onCustomizeHub?: () => void
  onDeleted?: () => void
  onCloned?: (id: string) => void
  onOpenProviders?: () => void
}

export function ProfileTopBar({
  profileId, profile: initialProfile, surface = 'hub', terminalOpen = false, configuring = false, rescue = false,
  onFiles, onTerminal, onBrowser, onConfigure, onReturnToHub,
  onModules, onCustomizeHub, onDeleted, onCloned, onOpenProviders,
}: ProfileTopBarProps) {
  const summary = useProfileSummary(profileId)
  const p = initialProfile ?? summary
  const machine = useMachine(profileId, p?.state ?? 'stopped')
  const guard = useEndingGuard(profileId, machine.act, machine.restart)
  const { view, act } = machine
  const running = view.shown === 'running'
  const exitAddr = useExitAddress(profileId, running)
  const memUse = useUsage()?.machines[profileId]
  const [renaming, setRenaming] = useState(false)
  const [appearanceOpen, setAppearanceOpen] = useState(false)
  const [connectState, setConnectState] = useState<{ open: boolean; appId?: string }>({ open: false })
  const [askingBrowser, setAskingBrowser] = useState(false)
  const [nameEl, setNameEl] = useState<HTMLElement | null>(null)
  const openConnect = useCallback((initialAppId?: string) => {
    setConnectState({ open: true, appId: initialAppId })
  }, [])
  const closeConnect = useCallback(() => setConnectState({ open: false }), [])

  useMachineToggleShortcut(view.action === 'stop' ? guard.stop : act, view.busy)

  const liveProfile = p ? (summary && !initialProfile ? summary : { ...p, state: view.shown }) : null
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
        className="@container/topbar flex h-(--workspace-topbar-height) shrink-0 items-center justify-between gap-2 overflow-hidden border-b border-border/60 px-3"
      >
        <TopBarStatus
          profileId={profileId} liveProfile={liveProfile} view={view} exitAddr={exitAddr}
          ramBytes={memUse?.memory} renaming={renaming} surface={surface} onNameEl={setNameEl}
          onStartRename={() => setRenaming(true)} onCommitRename={commitRename}
          onCancelRename={() => setRenaming(false)} onReturnToHub={onReturnToHub}
        />
        {liveProfile ? (
          <>
            <TopBarActions
              profileId={profileId} liveProfile={liveProfile} view={view} hasBrowser={hasBrowser}
              browserOnly={browserOnly} browserPrimary={browserPrimary} pageWaits={pageWaits}
              surface={surface} terminalOpen={terminalOpen} configuring={configuring}
              onFiles={onFiles} onBrowser={handleBrowser}
              onTerminal={onTerminal} onConfigure={onConfigure} onStart={act} onRestart={guard.restart} onStop={guard.stop}
              onRename={() => setRenaming(true)} onEditAppearance={() => setAppearanceOpen(true)}
              onOpenConnectDialog={openConnect} onModules={onModules} onCustomizeHub={onCustomizeHub}
              onDeleted={onDeleted} onCloned={onCloned}
            />
            <ProfileAppearancePopover profile={liveProfile} open={appearanceOpen} anchor={nameEl} onOpenChange={setAppearanceOpen} />
          </>
        ) : null}
      </div>
      {guard.dialog}
      <ConnectDialogHost
        profileId={profileId}
        open={connectState.open}
        initialAppId={connectState.appId}
        onClose={closeConnect}
        onOpenProviders={onOpenProviders}
      />
      <BrowserUpdateDialog open={askingBrowser} onClose={() => setAskingBrowser(false)} onRestart={guard.restart} onOpen={openBrowserNow} />
    </>
  )
}
