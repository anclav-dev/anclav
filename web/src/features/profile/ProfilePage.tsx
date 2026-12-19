/* A profile's page (`ControlHub` + Unified `ProfileSettingsView`):
   - Base canvas (`ControlHub`): active alerts only, 2 wide status blocks
     (`Network`, `System`), configurable work blocks (`Isolated Browser`,
     `Projects`), and Connected modules 1-line hairline list.
   - Unified Profile Settings (`ProfileSettingsView`): right-side Peek
     Slide-Over Drawer (~544 px) for every click from `ControlHub`, expanding
     to 100% Full Screen with a compact horizontal top tab strip (`Expand` or
     `Configure` in `ProfileTopBar`). Handles `network`, `system`, `ports`,
     `host-build`, `providers`, `modules`, `browser`, `device`, `vault`, and
     `projects`, with legacy deep-links redirecting cleanly. */
import { useCallback, useEffect, useState } from 'react'

import { runInTerminal, showTerminal, typeInTerminal } from '~/features/terminal'
import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { useProfileSummary } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { InlineButton } from '~/shared/ui/button'
import { ProfilePageSkeleton } from '~/shared/ui/page-skeletons'
import { VisibleText } from '~/shared/ui/visible-text'

import { ControlHub } from './ControlHub'
import { HostBuildSection } from './HostBuildSection'
import { ModulesSection, type ShownModule } from './ModulesSection'
import { NetworkSection } from './NetworkSection'
import { PortsSection } from './PortsSection'
import { ProfileSettingsView } from './ProfileSettingsView'
import type { ProfileView } from './profile-view'
import { cdLine } from './project-words'
import { ProjectsSection } from './ProjectsSection'
import { ProvidersSection, type ProvidersTab } from './ProvidersSection'
import { RemoteConnectLoadingPanel } from './RemoteConnectStatus'
import { useRemoteOpenProgress } from './remote-connect-hooks'
import { profileModulesOf, redirectForDisabledView, showsHostBuildSetting } from './sections'
import { SystemSection, type SystemTab } from './SystemSection'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'
import { useProfileDetail } from './useProfileDetail'

function legacyViewTarget(view: ProfileView, profile: ProfileDetail, agentsEnabled: boolean): ProfileView | null {
  if (view === 'resources' || view === 'processes') return 'system'
  // The old page between «Modules» and AI agents' settings is gone.
  if (view === 'agents') return agentsEnabled ? 'providers' : 'modules'
  if (view === 'journal' && agentsEnabled) return 'providers'
  if (view === 'ports' && profile.location !== 'local' && profile.runtimeMode !== 'direct_host') return 'overview'
  if (view === 'host-build' && !showsHostBuildSetting(profile)) return 'overview'
  return null
}

/** The module whose own settings `view` is, shown by `ModulesSection`. */
function shownModule(view: ProfileView): ShownModule | undefined {
  return view === 'browser' || view === 'device' || view === 'vault' ? view : undefined
}

function SettingsSectionBody({
  profile: p,
  effectiveView,
  agentsEnabled,
  systemTab,
  setSystemTab,
  providersTab,
  setProvidersTab,
  onChange,
  onView,
  onNetwork,
  onResources,
  onProviders,
  onSignIn,
  onRestart,
  onOpenTransfer,
  onOpenExtensionSettings,
  onOpenSecretsSettings,
}: {
  profile: ProfileDetail
  effectiveView: ProfileView
  agentsEnabled: boolean
  systemTab: SystemTab
  setSystemTab: (tab: SystemTab) => void
  providersTab: ProvidersTab
  setProvidersTab: (tab: ProvidersTab) => void
  onChange: (next: ProfileDetail) => void
  onView: (view: ProfileView, opts?: { replace?: boolean }) => void
  onNetwork: () => void
  onResources: () => void
  onProviders?: () => void
  onSignIn: (login: string) => void
  onRestart: () => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}) {
  const running = p.state === 'running'
  if (effectiveView === 'system') {
    return <SystemSection key={p.id} profile={p} onChange={onChange} tab={systemTab} onTabChange={setSystemTab} />
  }
  if (effectiveView === 'providers') {
    return (
      <ProvidersSection
        key={p.id}
        profile={p}
        onChange={onChange}
        onNetwork={onNetwork}
        onSessions={() => onView('processes')}
        onSignIn={onSignIn}
        onRestart={onRestart}
        tab={providersTab}
        onTabChange={setProvidersTab}
      />
    )
  }
  if (effectiveView === 'network') {
    return (
      <NetworkSection
        key={p.id}
        profile={p}
        agentsEnabled={agentsEnabled}
        onChange={onChange}
        onRestart={onRestart}
        onOpenPorts={() => onView('ports')}
      />
    )
  }
  if (effectiveView === 'ports') {
    return <PortsSection key={p.id} profile={p} running={running} showEmpty hideTitle />
  }
  if (effectiveView === 'host-build') {
    return (
      <HostBuildSection key={p.id} profile={p} onChange={onChange}
        onOpenProjects={() => onView('projects')} />
    )
  }
  if (effectiveView === 'projects') {
    return (
      <ProjectsSection
        key={p.id}
        profileId={p.id}
        running={running}
        profile={p}
        onProfileChange={onChange}
        onOpenProviders={onProviders}
        onOpenHostBuild={() => onView('host-build')}
        hideTitle
        onTerminal={project => {
          typeInTerminal(p.id, cdLine(project))
          showTerminal(p.id)
        }}
      />
    )
  }
  return (
    <ModulesSection
      key={p.id}
      profile={p}
      onChange={onChange}
      onResources={onResources}
      module={shownModule(effectiveView)}
      onOpen={onView}
      onOpenTransfer={onOpenTransfer}
      onOpenExtensionSettings={onOpenExtensionSettings}
      onOpenSecretsSettings={onOpenSecretsSettings}
    />
  )
}

function useSectionTabs(id: string, view: ProfileView) {
  const [systemTab, setSystemTab] = useState<SystemTab>(() => (view === 'processes' ? 'processes' : 'resources'))
  const [providersTab, setProvidersTab] = useState<ProvidersTab>(() => (view === 'journal' ? 'journal' : 'tools'))
  const [prev, setPrev] = useState({ id, view })

  if (prev.id !== id || prev.view !== view) {
    setPrev({ id, view })
    if (prev.id !== id) {
      setSystemTab('resources')
      setProvidersTab('tools')
    }
    if (view === 'resources') setSystemTab('resources')
    else if (view === 'processes') setSystemTab('processes')
    else if (view === 'journal') setProvidersTab('journal')
  }

  return { systemTab, setSystemTab, providersTab, setProvidersTab }
}

const SETTINGS_EXIT_MS = 150

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined' && Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches)
}

/** Keeps `ProfileSettingsView` mounted briefly on close so it fades out cleanly
 *  instead of hard-vanishing. Resets immediately when switching profiles. */
function useSettingsPresence(id: string, open: boolean, view: ProfileView, expanded: boolean) {
  const [state, setState] = useState<{
    id: string
    mounted: boolean
    closing: boolean
    view: ProfileView
    expanded: boolean
  }>(() => ({ id, mounted: open, closing: false, view, expanded }))

  if (state.id !== id) {
    setState({ id, mounted: open, closing: false, view, expanded })
  } else if (open) {
    if (!state.mounted || state.closing || state.view !== view || state.expanded !== expanded) {
      setState({ id, mounted: true, closing: false, view, expanded })
    }
  } else if (state.mounted && !state.closing) {
    if (prefersReducedMotion()) {
      setState({ id, mounted: false, closing: false, view, expanded })
    } else {
      setState(prev => ({ ...prev, closing: true }))
    }
  }

  useEffect(() => {
    if (!state.closing) return
    const timer = setTimeout(() => {
      setState(prev => (prev.closing ? { ...prev, mounted: false, closing: false } : prev))
    }, SETTINGS_EXIT_MS)
    return () => clearTimeout(timer)
  }, [state.closing])

  return state
}

type ProfilePageProps = {
  id: string
  /** Current section (`overview` shows Control Hub; others open `ProfileSettingsView`). */
  view: ProfileView
  /** False while covered by Files/Browser or a maximized terminal. */
  visible?: boolean
  /** Controlled Full-Screen vs Peek Drawer state (`false` = drawer, `true` = full screen). */
  settingsExpanded?: boolean
  onSettingsExpandedChange?: (expanded: boolean) => void
  onView: (view: ProfileView, opts?: { replace?: boolean }) => void
  onDeleted: () => void
  onCloned?: (id: string) => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}

export function ProfilePage({
  id, view, visible = true, settingsExpanded, onSettingsExpandedChange, onView, onDeleted,
  onOpenTransfer, onOpenExtensionSettings, onOpenSecretsSettings,
}: ProfilePageProps) {
  const { detail: p, error, gone, reload, replace } = useProfileDetail(id)
  const summary = useProfileSummary(id)
  const remoteOpen = useRemoteOpenProgress(id, !p && !error && summary?.location === 'server')
  const machine = useMachine(p?.id ?? id, p?.state ?? 'stopped')
  const guard = useEndingGuard(p?.id ?? id, machine.act, machine.restart)
  const { systemTab, setSystemTab, providersTab, setProvidersTab } = useSectionTabs(id, view)
  const [innerExpanded, setInnerExpanded] = useState(false)
  const expanded = settingsExpanded ?? innerExpanded
  const setExpanded = useCallback((next: boolean) => {
    if (settingsExpanded === undefined) setInnerExpanded(next)
    onSettingsExpandedChange?.(next)
  }, [settingsExpanded, onSettingsExpandedChange])

  const modules = profileModulesOf(p)
  const agentsEnabled = modules.agentsEnabled
  const disabledRedirect = p ? redirectForDisabledView(view, modules, p.browserCap === 'noLayer') : null
  const redirectTarget: ProfileView | null = p
    ? (disabledRedirect ?? legacyViewTarget(view, p, agentsEnabled))
    : null

  useEffect(() => {
    if (redirectTarget) onView(redirectTarget, { replace: true })
  }, [redirectTarget, onView])

  const closeSettings = useCallback(() => {
    setExpanded(false)
    onView('overview')
  }, [onView, setExpanded])

  const activeView = redirectTarget ?? view
  const settingsOpen = Boolean(p) && activeView !== 'overview'
  const settingsPresence = useSettingsPresence(id, settingsOpen, activeView, expanded)

  if (error) return <ProfileLoadError error={error} gone={gone} onDeleted={onDeleted} onRetry={reload} />
  if (!p) {
    if (summary?.location === 'server' && remoteOpen.showPanel) {
      return <RemoteConnectLoadingPanel profileName={summary.name} serverName={summary.serverName} phase={remoteOpen.phase} />
    }
    return <ProfilePageSkeleton />
  }

  const running = p.state === 'running'
  const signIn = (login: string) => {
    if (running) runInTerminal(p.id, login)
    else startMachineWithCheck(p.id).then(started => { if (started) runInTerminal(p.id, login) }, () => {})
  }
  const openDrawer = (next: ProfileView) => { setExpanded(false); onView(next) }
  const openNetwork = () => { requestSpotlight('profile:exit'); openDrawer('network') }
  const openResources = () => { setSystemTab('resources'); requestSpotlight('profile:resources'); onView('system') }
  const openProviders = agentsEnabled
    ? () => { setProvidersTab('tools'); requestSpotlight('profile:providers'); openDrawer('providers') }
    : undefined

  return (
    <div data-profile-page className="relative isolate flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <ControlHub
        profile={p}
        machine={machine}
        guard={guard}
        visible={visible && !(settingsOpen && expanded)}
        hiddenFromAssistive={settingsOpen}
        onChange={replace}
        onOpen={openDrawer}
        onOpenNetwork={openNetwork}
        onOpenProviders={openProviders}
        onRestart={guard.restart}
        onOpenTransfer={onOpenTransfer}
        onOpenExtensionSettings={onOpenExtensionSettings}
      />
      {settingsPresence.mounted ? (
        <div
          aria-hidden={settingsPresence.closing || undefined}
          inert={settingsPresence.closing || undefined}
          className={cn(
            'absolute inset-0 z-sheet transition-opacity duration-hover ease-out motion-reduce:transition-none',
            settingsPresence.closing ? 'pointer-events-none opacity-0' : 'opacity-100',
          )}
        >
          <ProfileSettingsView
            profile={p}
            view={settingsPresence.view}
            expanded={settingsPresence.expanded}
            onExpandedChange={setExpanded}
            onSelect={next => onView(next)}
            onClose={closeSettings}
          >
            <SettingsSectionBody
              profile={p}
              effectiveView={settingsPresence.view}
              agentsEnabled={agentsEnabled}
              systemTab={systemTab}
              setSystemTab={setSystemTab}
              providersTab={providersTab}
              setProvidersTab={setProvidersTab}
              onChange={replace}
              onView={onView}
              onNetwork={() => { requestSpotlight('profile:exit'); onView('network') }}
              onResources={openResources}
              onProviders={agentsEnabled ? () => { setProvidersTab('tools'); requestSpotlight('profile:providers'); onView('providers') } : undefined}
              onSignIn={signIn}
              onRestart={guard.restart}
              onOpenTransfer={onOpenTransfer}
              onOpenExtensionSettings={onOpenExtensionSettings}
              onOpenSecretsSettings={onOpenSecretsSettings}
            />
          </ProfileSettingsView>
        </div>
      ) : null}
      {guard.dialog}
    </div>
  )
}

function ProfileLoadError({ error, gone, onDeleted, onRetry }: {
  error: string
  gone: boolean
  onDeleted: () => void
  onRetry: () => void
}) {
  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col items-start gap-2 px-8 pt-8 text-sm narrow:px-4">
      <span className="text-foreground">{gone ? <VisibleText text={error} /> : t("Couldn't load this profile")}</span>
      {gone ? null : <span className="text-xs text-muted-foreground"><VisibleText text={error} /></span>}
      <InlineButton tone="muted" onClick={gone ? onDeleted : onRetry}>
        {gone ? t('Back to the profiles') : t('Retry')}
      </InlineButton>
    </div>
  )
}
