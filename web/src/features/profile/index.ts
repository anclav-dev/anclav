import { lazy } from 'react'

export const ProfilePage = lazy(() => import('./ProfilePage').then(m => ({ default: m.ProfilePage })))
export const ProcessWindow = lazy(() => import('./ProcessWindow').then(m => ({ default: m.ProcessWindow })))
export { TerminalPage } from './TerminalPage'
export { useMachine } from './useMachine'
export { isProfileView, rememberView, rememberedView, sidebarViewOf, type ProfileView } from './profile-view'
export {
  isAgentOnlyView, isBrowserOnlyProfile, isPersonaEnabled, PROFILE_NAV, PROFILE_NAV_GROUPS,
  profileModulesOf, profileNavGroups, profileNavLayout, redirectForDisabledView, SECTION_ICON, SECTION_LABEL,
  showsHostBuildSetting, showsProjectsAndConnect, type ProfileModulesState, type ProfileNavItem, type ProfileNavLayout,
} from './sections'
export { BrowserUpdateDialog } from './BrowserUpdateDialog'
export { commandLine } from './computer-tools-words'
export { ConnectEditorDialog } from './ConnectEditorDialog'
export { ExternalAppIcon } from './ConnectHandoffBox'
export { ProfileMenu } from './ProfileMenu'
export { SaveToComputerDialog } from './SaveToComputerDialog'
export { useEndingGuard } from './useEndingGuard'
export { openImageSettings, useBrowserOneClickInstall } from './useBrowserOneClickInstall'
export { useProjects } from './useProjects'
