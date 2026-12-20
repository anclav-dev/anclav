/* The app shell: the persistent sidebar (#080808) flush from y = 0, then the
   profile/page column (#0b0b0b) behind a hairline — straight edges, no rounded
   corner. On macOS the window buttons sit inside the unified 40 px header row
   (`styles/desktop.css`) with no separate strip above the frame. An active
   profile always shows `ProfileTopBar` above one of three clean workspace
   surfaces (`ControlHub` / `ProfileSettingsView`, `FilesWorkspace`, or 100%
   `BrowserWorkspace`), with the resizable multi-tab / split `TerminalDrawer`
   docked cleanly at the bottom. */
import { lazy, Suspense, useCallback, useEffect, useState, type ReactNode } from 'react'

import { isBrowserOnlyProfile, type ProfileView } from '~/features/profile'
import { NewProfileDialog, ProfilesSection, type CreatedProfileMeta } from '~/features/profiles'
import { UnlockStoreHost } from '~/features/settings'
import { onShowTerminalTab, runInTerminal } from '~/features/terminal'
import { refreshPendingTransfers, usePendingTransfers } from '~/features/transfer'
import { api } from '~/shared/api'
import { startAppUpdateMonitor } from '~/shared/app-update-store'
import { desktopPlatform } from '~/shared/lib/platform'
import { reconcileDirectBrowserAutoInstalls } from '~/shared/direct-browser-setup'
import { listenCrossWindowToastActions, onRequestImageSetup } from '~/shared/failure-toast'
import { startHostPressureMonitor } from '~/shared/host-pressure'
import { initImageUpdateCheck } from '~/shared/image-update-store'
import { cn } from '~/shared/lib/cn'
import { watchSidebarWidth } from '~/shared/lib/panel-size'
import { useShortcutHints } from '~/shared/lib/shortcut-hints'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { useProfiles, useProfileSummary } from '~/shared/profiles-store'
import { STORAGE_KEYS, readStored, writeStored } from '~/shared/storage'
import { ContextMenuHost } from '~/shared/ui/context-menu'
import { BrowserWorkspaceSkeleton, FilesWorkspaceSkeleton, TerminalDrawerSkeleton } from '~/shared/ui/page-skeletons'
import { onWinEngineBecameRunnable, useSuppressLocalImageGate } from '~/shared/win-engine-store'

import { AppSidebar } from './AppSidebar'
import { useBrowserPages } from './browser-pages'
import { CloseGuard } from './CloseGuard'
import { IdleGraceBanner } from './IdleGraceBanner'
import { ImageGate } from './ImageGate'
import { GALLERY, PageView } from './PageView'
import { setProfileSettingsExpanded, useProfileConfigure } from './profile-configure'
import { ProfileTopBar } from './ProfileTopBar'
import { ProgramPageDialog } from './ProgramPageDialog'
import { QuitGuard } from './QuitGuard'
import { ReleaseHighlightsDialog } from './ReleaseHighlightsDialog'
import { SidebarToggle } from './SidebarToggle'
import { StarPrompt } from './StarPrompt'
import { TelemetryPrompt } from './TelemetryPrompt'
import { StartGate } from './StartGate'
import { StartResourceHost } from './StartResourceHost'
import { SwipeNavigation } from './SwipeNavigation'
import { COMPONENTS, OVERVIEW, SETTINGS, type TabItem } from './tabs'
import { ToolAskDialog } from './ToolAskDialog'
import { useAddress } from './useAddress'
import { useAppKeys } from './useAppKeys'
import { WinEngineBanner } from './WinEngineBanner'
import type { WorkspaceSurface } from './workspace-mode-model'
import { dropProfile, followProfiles, startWorkspaces, useWorkspace, workspaces } from './workspace-mode-store'
import { WorkspaceTopBar } from './WorkspaceTopBar'

const ProfileSwitcher = lazy(() => import('./ProfileSwitcher').then(m => ({ default: m.ProfileSwitcher })))
const FilesWorkspace = lazy(() => import('./FilesWorkspace').then(m => ({ default: m.FilesWorkspace })))
const BrowserWorkspace = lazy(() => import('./BrowserWorkspace').then(m => ({ default: m.BrowserWorkspace })))
const TerminalDrawer = lazy(() => import('./TerminalDrawer').then(m => ({ default: m.TerminalDrawer })))

const MAIN_TABS: TabItem[] = [OVERVIEW]
const BOTTOM_TABS: TabItem[] = GALLERY ? [SETTINGS, COMPONENTS] : [SETTINGS]

startWorkspaces()

/** The sidebar is collapsed — by the button or ⌘B; collapsed, it slides out
 *  over the page when the mouse is at the left edge (`peek`). */
function useCollapsed() {
  const [collapsed, setCollapsed] = useState(() => readStored(STORAGE_KEYS.sidebarCollapsed) === '1')
  const [peek, setPeek] = useState(false)
  const toggle = useCallback(() => {
    setPeek(false)
    setCollapsed(v => {
      writeStored(STORAGE_KEYS.sidebarCollapsed, v ? '0' : '1')
      return !v
    })
  }, [])
  return { collapsed, peek, setPeek, toggle }
}

/** Auto-enters 100% `Browser` mode on first entry into a running `Private Browser`
 *  profile (unless the user already picked a surface for it in this session). */
function PrivateBrowserAutoEnter({ profile }: { profile: string | null }) {
  const summary = useProfileSummary(profile ?? '')
  useEffect(() => {
    if (!profile || !summary) return
    if (summary.state === 'running' && summary.browserCap === 'ready' && isBrowserOnlyProfile(summary)) {
      workspaces.autoEnterBrowser(profile)
    }
  }, [profile, summary])
  return null
}

/** Keeps workspace state synced with profile list, terminal requests, menu-bar
 *  picks, and staged session transfers without re-rendering `<App />`. */
function ProfileFollower({ openProfile, openSettings, openTransfer }: {
  openProfile: (id: string) => void
  openSettings: () => void
  openTransfer: (id: string) => void
}) {
  const { state: list } = useProfiles()
  useEffect(() => {
    if (list.status !== 'ready') return
    followProfiles(new Set(list.profiles.map(p => p.id)))
    reconcileDirectBrowserAutoInstalls(list.profiles, runInTerminal)
  }, [list])
  useEffect(() => onShowTerminalTab(id => {
    openProfile(id)
    workspaces.showTerminal(id)
  }), [openProfile])
  useEffect(() => api.onOpenProfile(openProfile), [openProfile])
  useEffect(() => api.onOpenSettings(openSettings), [openSettings])
  useEffect(() => listenCrossWindowToastActions(), [])
  useEffect(() => api.onTransferStaged(id => {
    void refreshPendingTransfers()
    openTransfer(id)
  }), [openTransfer])
  useEffect(() => startHostPressureMonitor(), [])
  useEffect(() => {
    startAppUpdateMonitor()
    void initImageUpdateCheck()
    const sync = () => {
      void refreshPendingTransfers().then(([newest]) => {
        if (!window.location.hash && newest && Math.floor(Date.now() / 1000) - newest.createdAtUnix <= 60) openTransfer(newest.id)
      })
    }
    sync()
    return onWinEngineBecameRunnable(sync)
  }, [openTransfer])
  return null
}

function useLazyMount(open: boolean): boolean {
  const [mounted, setMounted] = useState(open)
  if (open && !mounted) setMounted(true)
  return mounted
}

function AppDialogs({ creating, onCreatingChange, onCreated, onSetupImage, switching, onSwitchingChange, onPick }: {
  creating: boolean
  onCreatingChange: (open: boolean) => void
  onCreated: (id: string, opts?: CreatedProfileMeta) => void
  onSetupImage: () => void
  switching: boolean
  onSwitchingChange: (open: boolean) => void
  onPick: (id: string) => void
}) {
  const mountNew = useLazyMount(creating)
  const mountSwitch = useLazyMount(switching)
  return (
    <>
      {mountNew ? (
        <Suspense fallback={null}>
          <NewProfileDialog open={creating} onOpenChange={onCreatingChange} onCreated={onCreated} onSetupImage={onSetupImage} />
        </Suspense>
      ) : null}
      {mountSwitch ? (
        <Suspense fallback={null}>
          <ProfileSwitcher open={switching} onOpenChange={onSwitchingChange} onPick={onPick} />
        </Suspense>
      ) : null}
    </>
  )
}

function CollapsedSidebarRescue({ pendingTransferCount = 0, onToggle, onPeek }: {
  pendingTransferCount?: number; onToggle: () => void; onPeek: () => void
}) {
  return (
    <>
      <div data-desktop-collapsed-toggle
        className="fixed top-0 z-sticky flex h-(--workspace-topbar-height) items-center narrow:hidden">
        <SidebarToggle size="icon-xs" collapsed attentionCount={pendingTransferCount} onToggle={onToggle} />
      </div>
      <div aria-hidden className="fixed inset-y-0 left-0 z-sidebar w-2 narrow:hidden" onMouseEnter={onPeek} />
    </>
  )
}

function MainTopBar({
  profile, isSettings, folded, surface, terminalOpen, configuring,
  onConfigure, onOpenView, onOpenSettings, onHome, onDeleted, onCloned,
}: {
  profile: string | null
  isSettings: boolean
  folded: boolean
  surface: WorkspaceSurface
  terminalOpen: boolean
  configuring: boolean
  onConfigure: (id: string) => void
  /** Shows a view of the profile's page with its settings docked at the side. */
  onOpenView: (id: string, view: ProfileView) => void
  onOpenSettings: (id: string, view: ProfileView) => void
  onHome: (id: string) => void
  onDeleted: (id: string) => void
  onCloned: (id: string) => void
}) {
  const showProfileBar = !isSettings && profile !== null
  const showWorkspaceBar = !isSettings && profile === null && folded
  if (showProfileBar && profile) {
    return (
      <ProfileTopBar
        key={profile} profileId={profile} surface={surface} terminalOpen={terminalOpen} configuring={configuring} rescue={folded}
        onFiles={() => workspaces.toggleFiles(profile)} onBrowser={() => workspaces.toggleBrowser(profile)}
        onTerminal={() => workspaces.toggleTerminal(profile)} onConfigure={() => onConfigure(profile)}
        onReturnToHub={() => onHome(profile)} onOpenSettings={view => onOpenSettings(profile, view)}
        onModules={() => onOpenView(profile, 'modules')} onCustomizeHub={() => onOpenView(profile, 'overview')}
        onOpenProviders={() => onOpenView(profile, 'providers')} onDeleted={() => onDeleted(profile)} onCloned={onCloned}
      />
    )
  }
  if (showWorkspaceBar) return <WorkspaceTopBar rescue={folded} />
  const platform = !isSettings ? desktopPlatform() : null
  if (platform === 'windows') return <div data-tauri-drag-region aria-hidden className="h-(--workspace-topbar-height) shrink-0 narrow:hidden" />
  return platform === 'mac' ? <div data-tauri-drag-region aria-hidden className="h-8 shrink-0 narrow:hidden" /> : null
}

const TERMINAL_EXIT_MS = 140

function ProfileWorkspaceBody({ profile, surface, terminalOpen, terminalMaximized, workspace, page }: {
  profile: string | null; surface: WorkspaceSurface; terminalOpen: boolean; terminalMaximized: boolean
  workspace: ReturnType<typeof useWorkspace>; page: ReactNode
}) {
  const [exiting, setExiting] = useState(false)
  const [prev, setPrev] = useState({ profile, open: terminalOpen, max: terminalMaximized })
  if (prev.profile !== profile || prev.open !== terminalOpen || prev.max !== terminalMaximized) {
    const reduced = Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)
    setPrev({ profile, open: terminalOpen, max: terminalMaximized })
    setExiting(prev.profile === profile && prev.open && !terminalOpen && !prev.max && !reduced)
  }
  useEffect(() => {
    if (!exiting) return
    const id = window.setTimeout(() => setExiting(false), TERMINAL_EXIT_MS)
    return () => window.clearTimeout(id)
  }, [exiting])

  return (
    <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
      <div hidden={terminalMaximized} className={cn('relative flex min-h-0 flex-1', terminalMaximized && 'hidden')}>
        {page}
        {profile && surface === 'files' ? (
          <Suspense fallback={<FilesWorkspaceSkeleton />}>
            <FilesWorkspace key={profile} profile={profile} files={workspace.files} />
          </Suspense>
        ) : null}
        {profile && surface === 'browser' ? (
          <Suspense fallback={<BrowserWorkspaceSkeleton />}>
            <BrowserWorkspace key={profile} profile={profile} browser={workspace.browser} />
          </Suspense>
        ) : null}
      </div>
      {profile && (terminalOpen || exiting) ? (
        <Suspense fallback={<TerminalDrawerSkeleton maximized={terminalMaximized} />}>
          <TerminalDrawer key={profile} profile={profile} terminal={workspace.terminal}
            closing={!terminalOpen && exiting} onCloseAnimationEnd={() => setExiting(false)} />
        </Suspense>
      ) : null}
    </div>
  )
}

function useSetupState(suppressImageGate: boolean) {
  const [setupTick, setSetupTick] = useState(0)
  const [imageRev, setImageRev] = useState(0)
  const reopenSetup = useCallback(() => setSetupTick(n => n + 1), [])
  const onImageInstalled = useCallback(() => setImageRev(n => n + 1), [])
  useEffect(
    () => (suppressImageGate ? undefined : onRequestImageSetup(reopenSetup)),
    [suppressImageGate, reopenSetup],
  )
  return { setupTick, imageRev, reopenSetup, onImageInstalled }
}

export function App() {
  const {
    address, view, canGoBack, canGoForward, goBack, goForward,
    open, openSettingsSection, openProfile: openPage, showView, openTransfer,
  } = useAddress(GALLERY)
  const { tab, transfer, transferProfile } = address
  const profile = tab === 'overview' && !transfer ? address.profile : null
  const pendingTransfers = usePendingTransfers()
  const suppressImageGate = useSuppressLocalImageGate()
  const workspace = useWorkspace(profile)
  const [creating, setCreating] = useState(false)
  const [switching, setSwitching] = useState(false)
  const { setupTick, imageRev, reopenSetup, onImageInstalled } = useSetupState(suppressImageGate)
  const { collapsed, peek, setPeek, toggle } = useCollapsed()
  const terminalOpen = profile !== null && workspace.terminal.open
  const terminalMaximized = terminalOpen && workspace.terminal.maximized
  const surface = profile !== null ? workspace.surface : 'hub'
  const { configuring, settingsExpanded, toggleConfigure, openSettingsAt } = useProfileConfigure(
    profile, view, surface, terminalMaximized, showView, workspaces.showHub,
  )
  const openProfile = useCallback((id: string | null, shown?: ProfileView) => {
    if (id) { if (shown) workspaces.showHub(id); openPage(id, shown) } else { open('overview') }
  }, [open, openPage])
  const stepBack = useCallback(() => { const next = goBack(); if (next?.profile) workspaces.showHub(next.profile) }, [goBack])
  const stepForward = useCallback(() => { const next = goForward(); if (next?.profile) workspaces.showHub(next.profile) }, [goForward])
  const newProfile = useCallback(() => setCreating(true), [])
  const openSwitcher = useCallback(() => setSwitching(true), [])
  const openSettings = useCallback(() => open('settings'), [open])
  const openExtensionSettings = useCallback(() => { requestSpotlight('settings:browser-extension'); openSettingsSection('integrations') }, [openSettingsSection])
  const openSecretsSettings = useCallback(() => { requestSpotlight('settings:secret-store'); openSettingsSection('security') }, [openSettingsSection])
  const enterProfile = useCallback((id: string) => { openPage(id) }, [openPage])
  const pickProfile = useCallback((id: string) => {
    if (id === profile) {
      setProfileSettingsExpanded(id, false)
      workspaces.showHub(id)
      if (view && view !== 'overview') showView(id, 'overview')
      return
    }
    openPage(id)
  }, [profile, view, openPage, showView])
  const handleDeleted = useCallback((id: string) => { dropProfile(id); openProfile(null) }, [openProfile])
  useBrowserPages(enterProfile)
  useAppKeys({ profile, onToggleSidebar: toggle, onSettings: openSettings, onProfileSettings: toggleConfigure, onProfile: pickProfile, onNewProfile: newProfile, onSwitcher: openSwitcher })
  useShortcutHints()
  useEffect(() => watchSidebarWidth(), [])

  const pick = (item: TabItem) => (item.id === 'overview' ? openProfile(null) : open(item.id))
  const folded = collapsed
  const rescue = collapsed && !peek
  const isSettings = tab === 'settings'
  const pendingCount = !transfer ? pendingTransfers.length : 0
  const openFirstTransfer = () => { if (pendingTransfers[0]) openTransfer(pendingTransfers[0].id) }

  return (
    <>
      <ProfileFollower openProfile={enterProfile} openSettings={openSettings} openTransfer={openTransfer} />
      <PrivateBrowserAutoEnter profile={profile} />
      <ContextMenuHost />
      <ProgramPageDialog />
      <StartGate />
      <StartResourceHost />
      <StarPrompt />
      <ReleaseHighlightsDialog onOpenSettings={openSettingsSection} />
      <TelemetryPrompt />
      <IdleGraceBanner />
      {suppressImageGate ? null : <ImageGate reopenTick={setupTick} onInstalled={onImageInstalled} onCreateFirstProfile={newProfile} onConnectServer={() => { requestSpotlight('settings:servers'); openSettingsSection('integrations') }} />}
      <UnlockStoreHost />
      <CloseGuard />
      <QuitGuard />
      <ToolAskDialog />
      <SwipeNavigation canBack={canGoBack} canForward={canGoForward} onBack={stepBack} onForward={stepForward} />
      <div data-app-frame data-sidebar-collapsed={folded ? '' : undefined}
        className={cn('grid h-dvh min-h-0 min-w-0 grid-rows-[minmax(0,1fr)] narrow:grid-cols-1 narrow:grid-rows-[auto_minmax(0,1fr)] has-data-[sidebar-look=rail]:grid-cols-[3.5rem_minmax(0,1fr)]',
          folded ? 'grid-cols-[minmax(0,1fr)]' : 'grid-cols-[var(--app-sidebar-width,236px)_minmax(0,1fr)]')}>
        {rescue ? <CollapsedSidebarRescue pendingTransferCount={pendingCount} onToggle={toggle} onPeek={() => setPeek(true)} /> : null}
        <AppSidebar tab={tab} selectedTab={tab === 'overview' && (profile || transfer) ? null : tab} mainTabs={MAIN_TABS} bottomTabs={BOTTOM_TABS}
          collapsed={folded} peek={peek} onToggleCollapsed={toggle} onPeekEnd={() => setPeek(false)}
          onHome={() => openProfile(null)} onNewProfile={newProfile} onSwitcher={openSwitcher} onSelectProfile={pickProfile}
          pendingTransferCount={pendingCount} onOpenTransfer={openFirstTransfer} onPick={pick} onStep={open}
          list={<ProfilesSection selectedId={profile} onSelect={pickProfile} onDeleted={id => { if (id === profile) handleDeleted(id); else dropProfile(id) }} />} />
        <div className={cn('flex min-h-0 min-w-0 flex-col bg-background', !folded && 'border-l border-border/60 narrow:border-0')}>
          <MainTopBar
            profile={profile} isSettings={isSettings} folded={folded}
            surface={surface} terminalOpen={terminalOpen} configuring={configuring}
            onConfigure={toggleConfigure} onOpenSettings={openSettingsAt} onHome={pickProfile}
            onOpenView={(id, v) => { setProfileSettingsExpanded(id, false); workspaces.showHub(id); showView(id, v) }}
            onDeleted={handleDeleted} onCloned={id => openProfile(id, 'overview')}
          />
          <WinEngineBanner rescue={isSettings && folded} topBar={isSettings} />
          <ProfileWorkspaceBody
            profile={profile} surface={surface} terminalOpen={terminalOpen}
            terminalMaximized={terminalMaximized} workspace={workspace}
            page={(
              <PageView
                tab={tab} profile={profile} view={view}
                settingsExpanded={settingsExpanded}
                onSettingsExpandedChange={expanded => { if (profile) setProfileSettingsExpanded(profile, expanded) }}
                transfer={transfer} transferProfile={transferProfile}
                hidden={profile !== null && surface !== 'hub'} visible={!terminalMaximized && !(profile !== null && surface !== 'hub')} onProfile={openProfile} onView={showView}
                onNewProfile={newProfile} onSwitcher={openSwitcher} onTransfer={openTransfer}
                onOpenExtensionSettings={openExtensionSettings} onOpenSecretsSettings={openSecretsSettings}
                onOverview={() => openProfile(null)} onSetupImage={reopenSetup} imageRev={imageRev}
                onDeleted={handleDeleted}
              />
            )}
          />
        </div>
        <AppDialogs creating={creating} onCreatingChange={setCreating} onCreated={(id, opts) => openProfile(id, opts?.view ?? 'overview')}
          onSetupImage={reopenSetup} switching={switching} onSwitchingChange={setSwitching} onPick={pickProfile} />
      </div>
    </>
  )
}
