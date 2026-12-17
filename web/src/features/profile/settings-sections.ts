/* Which sections a profile's settings have, in their order: the expanded
   settings' list (`ProfileSettingsNav`) and the docked drawer's menu. */
import {
  BlocksIcon, BotIcon, CableIcon, CompassIcon, GaugeIcon, HammerIcon, KeyRoundIcon, MonitorIcon, RouteIcon,
} from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'

import type { ProfileView } from './profile-view'
import { profileModulesOf, showsHostBuildSetting, type SectionIcon } from './sections'

export type SettingsSectionItem = {
  id: ProfileView
  label: string
  icon: SectionIcon
}

/** The settings sections this profile has, in their order. */
export function settingsSections(profile: ProfileDetail): readonly SettingsSectionItem[] {
  const modules = profileModulesOf(profile)
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const items: SettingsSectionItem[] = [
    { id: 'network', label: t('Network'), icon: RouteIcon },
    { id: 'system', label: t('System'), icon: GaugeIcon },
  ]
  if (profile.location === 'local' || isDirectHost) {
    items.push({ id: 'ports', label: t('Ports'), icon: CableIcon })
  }
  if (!isDirectHost && showsHostBuildSetting(profile)) {
    items.push({ id: 'host-build', label: t('Computer bridge'), icon: HammerIcon })
  }
  if (modules.agentsEnabled) items.push({ id: 'providers', label: t('AI Agents'), icon: BotIcon })
  if (modules.browserEnabled) items.push({ id: 'browser', label: t('Browser'), icon: CompassIcon })
  if (modules.vaultEnabled) items.push({ id: 'vault', label: t('Vault'), icon: KeyRoundIcon })
  if (!isDirectHost && modules.personaEnabled) items.push({ id: 'device', label: t('Device'), icon: MonitorIcon })
  items.push({ id: 'modules', label: t('Modules'), icon: BlocksIcon })
  return items
}
