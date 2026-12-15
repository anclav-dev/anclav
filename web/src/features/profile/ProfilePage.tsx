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
import { requestSpotlight } from '~/shared/lib/spotlight'
import { startMachineWithCheck } from '~/shared/start-resources'
import { InlineButton } from '~/shared/ui/button'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { ControlHub } from './ControlHub'
import { HostBuildSection } from './HostBuildSection'
import { ModulesSection } from './ModulesSection'
import { NetworkSection } from './NetworkSection'
import { PortsSection } from './PortsSection'
import { ProfileSettingsView } from './ProfileSettingsView'
import type { ProfileView } from './profile-view'
import { cdLine } from './project-words'
import { ProjectsSection } from './ProjectsSection'
import { ProvidersSection, type ProvidersTab } from './ProvidersSection'
import { profileModulesOf, redirectForDisabledView, showsHostBuildSetting } from './sections'
import { SystemSection, type SystemTab } from './SystemSection'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'
import { useProfileDetail } from './useProfileDetail'

function legacyViewTarget(view: ProfileView, profile: ProfileDetail, agentsEnabled: boolean): ProfileView | null {
  if (view === 'resources' || view === 'processes') return 'system'
  if (view === 'journal' && agentsEnabled) return 'providers'
  if (view === 'ports' && profile.location !== 'local' && profile.runtimeMode !== 'direct_host') return 'overview'
  if (view === 'host-build' && !showsHostBuildSetting(profile)) return 'overview'
  return null
}

function isModuleDetailView(view: ProfileView): boolean {
  return view === 'agents' || view === 'browser' || view === 'device' || view === 'vault'
}

function SettingsSectionBody({
  profile: p,
  effectiveView,
  agentsEnabled,
  systemTab,
  setSystemTab,
  providersTab,
  setProvidersTab,
  fromModules,
  setFromModules,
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
  fromModules: boolean
  setFromModules: (next: boolean) => void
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
    return <HostBuildSection key={p.id} profile={p} onChange={onChange} onRestart={onRestart} />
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
        onRestart={onRestart}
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
      onProviders={onProviders}
      initialFocus={effectiveView === 'agents' || effectiveView === 'browser' || effectiveView === 'device' || effectiveView === 'vault' ? effectiveView : undefined}
      onFocusChange={next => {
        setFromModules(next !== null)
        onView(next ?? 'modules')
      }}
      hideDetailHeader={!fromModules}
      onOpenTransfer={onOpenTransfer}
      onOpenExtensionSettings={onOpenExtensionSettings}
      onOpenSecretsSettings={onOpenSecretsSettings}
    />
  )
}

function useSectionTabs(id: string, view: ProfileView) {
  const [systemTab, setSystemTab] = useState<SystemTab>(() => (view === 'processes' ? 'processes' : 'resources'))
  const [providersTab, setProvidersTab] = useState<ProvidersTab>(() => (view === 'journal' ? 'journal' : 'tools'))
  const [fromModules, setFromModules] = useState(() => view === 'agents')
  const [prev, setPrev] = useState({ id, view })

  if (prev.id !== id || prev.view !== view) {
    setPrev({ id, view })
    if (prev.id !== id) {
      setSystemTab('resources')
      setProvidersTab('tools')
      setFromModules(view === 'agents')
    } else if (view === 'agents') {
      setFromModules(true)
    } else if (!isModuleDetailView(view)) {
      setFromModules(false)
    }
    if (view === 'resources') setSystemTab('resources')
    else if (view === 'processes') setSystemTab('processes')
    else if (view === 'journal') setProvidersTab('journal')
  }

  return { systemTab, setSystemTab, providersTab, setProvidersTab, fromModules, setFromModules }
}

export function ProfilePage({
  id, view, settingsExpanded, onSettingsExpandedChange, onView, onDeleted,
  onOpenTransfer, onOpenExtensionSettings, onOpenSecretsSettings,
}: {
  id: string
  /** Current section (`overview` shows Control Hub; others open `ProfileSettingsView`). */
  view: ProfileView
  /** Controlled Full-Screen vs Peek Drawer state (`false` = drawer, `true` = full screen). */
  settingsExpanded?: boolean
  onSettingsExpandedChange?: (expanded: boolean) => void
  onView: (view: ProfileView, opts?: { replace?: boolean }) => void
  onDeleted: () => void
  onCloned?: (id: string) => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
  onOpenSecretsSettings?: () => void
}) {
  const { detail: p, error, gone, reload, replace } = useProfileDetail(id)
  const machine = useMachine(p?.id ?? id, p?.state ?? 'stopped')
  const guard = useEndingGuard(p?.id ?? id, machine.act, machine.restart)
  const { systemTab, setSystemTab, providersTab, setProvidersTab, fromModules, setFromModules } = useSectionTabs(id, view)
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

  if (error) return <ProfileLoadError error={error} gone={gone} onDeleted={onDeleted} onRetry={reload} />
  if (!p) return <ProfileSkeleton />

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
  const activeView = redirectTarget ?? view
  const settingsOpen = activeView !== 'overview'

  return (
    <div data-profile-page className="relative isolate flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <ControlHub
        profile={p}
        machine={machine}
        guard={guard}
        hiddenFromAssistive={settingsOpen}
        onChange={replace}
        onOpen={openDrawer}
        onOpenNetwork={openNetwork}
        onOpenProviders={openProviders}
        onRestart={guard.restart}
        onOpenTransfer={onOpenTransfer}
        onOpenExtensionSettings={onOpenExtensionSettings}
      />
      {settingsOpen ? (
        <ProfileSettingsView
          profile={p}
          view={activeView}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onSelect={next => { setFromModules(false); onView(next) }}
          onClose={closeSettings}
        >
          <SettingsSectionBody
            profile={p}
            effectiveView={activeView}
            agentsEnabled={agentsEnabled}
            systemTab={systemTab}
            setSystemTab={setSystemTab}
            providersTab={providersTab}
            setProvidersTab={setProvidersTab}
            fromModules={fromModules}
            setFromModules={setFromModules}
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

function ProfileSkeleton() {
  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-8 py-6 narrow:px-4" aria-busy="true" aria-label={t('Loading the profile')}>
      <Skeleton className="h-20 w-full rounded-lg" />
      <Skeleton className="h-32 w-full" />
      <Skeleton className="h-48 w-full" />
    </div>
  )
}
