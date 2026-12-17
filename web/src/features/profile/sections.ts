/* What a profile offers in the sidebar: a compact, flat 3–6 item top-level list
   adapted to active modules with zero extra indent:
   - AI Agent: Overview, Providers, Browser, Network, System (5)
   - Private Browser: Overview, Browser, Vault, Identity, Network, System (6)
   - Clean Linux: Overview, Network, System (3)
   Turning modules on/off lives behind a quiet «Customize…» button at the bottom
   of ProfileNav and «Modules…» inside ProfileMenu. */
import type { ComponentType } from 'react'
import {
  ActivityIcon, BlocksIcon, BotIcon, CableIcon, CompassIcon, FolderSyncIcon, GaugeIcon, HammerIcon,
  KeyRoundIcon, LayoutDashboardIcon, MonitorIcon, RouteIcon, ScrollTextIcon,
} from 'lucide-react'

import type { HostBuildMode, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import {
  isAgentsEnabled, isBrowserEnabled, isBrowserOnlyProfile, isPersonaEnabled, isVaultEnabled,
  profileModulesOf, showsProjectsAndConnect, type ProfileModeInput, type ProfileModulesState,
} from '~/shared/profile-modes'

import type { ProfileView } from './profile-view'

export {
  isAgentsEnabled, isBrowserEnabled, isBrowserOnlyProfile, isPersonaEnabled, isVaultEnabled,
  profileModulesOf, showsProjectsAndConnect, type ProfileModulesState,
}

export type SectionIcon = ComponentType<{ className?: string; 'aria-hidden'?: boolean }>

export type ProfileNavItem = { id: ProfileView; label: string; icon: SectionIcon }

export type ProfileNavLayout = {
  /** Flat top-level sidebar items (3–6 depending on active modules), zero indent. */
  items: readonly ProfileNavItem[]
  /** Active module items included directly in `items`. */
  activeModuleItems: readonly ProfileNavItem[]
  /** Quiet bottom action opening the Modules catalog (`view === 'modules'`). */
  customizeItem: ProfileNavItem
}

export const SECTION_LABEL: Record<ProfileView, string> = {
  overview: t('Overview'),
  providers: t('AI Agents'),
  network: t('Network'),
  system: t('System'),
  ports: t('Ports'),
  'host-build': t('Computer bridge'),
  projects: t('Projects'),
  resources: t('Resources'),
  processes: t('Processes'),
  journal: t('Journal'),
  modules: t('Modules'),
  agents: t('AI Agents'),
  browser: t('Browser'),
  device: t('Device'),
  vault: t('Vault'),
}

export const SECTION_ICON: Record<ProfileView, SectionIcon> = {
  overview: LayoutDashboardIcon,
  providers: BotIcon,
  network: RouteIcon,
  system: GaugeIcon,
  ports: CableIcon,
  'host-build': HammerIcon,
  projects: FolderSyncIcon,
  resources: GaugeIcon,
  processes: ActivityIcon,
  journal: ScrollTextIcon,
  modules: BlocksIcon,
  agents: BotIcon,
  browser: CompassIcon,
  device: MonitorIcon,
  vault: KeyRoundIcon,
}

/** Whether «Computer bridge» shows at all: hidden while it is redesigned as
 *  «Computer tools» (the person's decision); its core part and the command
 *  line stay. One switch for every place that offers it. */
export const COMPUTER_BRIDGE_SHOWN = false

/** True when the Host build setting is relevant for this profile in Profile Settings. */
export function showsHostBuildSetting(
  profile: (Exclude<ProfileModeInput, null | undefined> & {
    location?: ProfileDetail['location']
    hostBuildEnabled?: boolean
    hostBuildMode?: HostBuildMode
  }) | null | undefined,
): boolean {
  if (!COMPUTER_BRIDGE_SHOWN || !profile || profile.location !== 'local') return false
  return showsProjectsAndConnect(profile)
    || profile.hostBuildEnabled === true
    || (profile.hostBuildMode !== undefined && profile.hostBuildMode !== 'off')
}

const navItem = (id: ProfileView): ProfileNavItem => ({ id, label: SECTION_LABEL[id], icon: SECTION_ICON[id] })

/** Where a module card's «Configure» leads: the module's own settings section. */
export function moduleSection(id: 'agents' | 'browser' | 'device' | 'vault'): ProfileView {
  return id === 'agents' ? 'providers' : id
}

/** Sections shown only while the profile's AI agents module is enabled. */
export function isAgentOnlyView(view: ProfileView | null): boolean {
  return view === 'providers' || view === 'journal'
}

/** Where to redirect (`replaceState`) when a module is disabled while viewing
 *  its sidebar section, or `null` if the current view remains accessible. */
export function redirectForDisabledView(
  view: ProfileView | null,
  modules: ProfileModulesState,
  browserNoLayer = false,
): 'overview' | 'modules' | null {
  if (!modules.agentsEnabled && isAgentOnlyView(view)) return 'overview'
  if (view === 'browser' && !modules.browserEnabled && !browserNoLayer) return 'modules'
  if (view === 'device' && !modules.personaEnabled) return 'modules'
  if (view === 'vault' && !modules.vaultEnabled) return 'modules'
  return null
}

/** Compact flat top-level navigation layout for a profile's active modules. */
export function profileNavLayout(modules: ProfileModulesState): ProfileNavLayout {
  const activeModuleItems: ProfileNavItem[] = [
    ...(modules.agentsEnabled ? [navItem('providers')] : []),
    ...(modules.browserEnabled ? [navItem('browser')] : []),
    ...(modules.vaultEnabled ? [navItem('vault')] : []),
    ...(modules.personaEnabled ? [navItem('device')] : []),
  ]
  const items: ProfileNavItem[] = [
    navItem('overview'),
    ...activeModuleItems,
    navItem('network'),
    navItem('system'),
  ]
  return {
    items,
    activeModuleItems,
    customizeItem: { id: 'modules', label: t('Customize…'), icon: BlocksIcon },
  }
}

/** Flat sidebar groups for a given module state (or legacy `agentsEnabled` flag). */
export function profileNavGroups(
  input: boolean | ProfileModulesState,
): readonly (readonly ProfileNavItem[])[] {
  const modules: ProfileModulesState = typeof input === 'boolean'
    ? { agentsEnabled: input, browserEnabled: false, personaEnabled: false, vaultEnabled: false }
    : input
  return [profileNavLayout(modules).items]
}

/** Default navigation groups for the default AI Agent preset (5 items). */
export const PROFILE_NAV_GROUPS: readonly (readonly ProfileNavItem[])[] = profileNavGroups({
  agentsEnabled: true,
  browserEnabled: true,
  personaEnabled: false,
  vaultEnabled: false,
})

export const PROFILE_NAV: readonly ProfileNavItem[] = PROFILE_NAV_GROUPS.flat()
