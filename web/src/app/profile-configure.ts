/* `ProfileTopBar` «Configure» button logic: remembers the last visited Profile
   Settings section and Drawer vs Full-Screen expansion state per profile
   (cleaned up on profile deletion/prune), and opens Full-Screen Profile Settings
   directly from any workspace surface (`Control Hub`, `Files`, `Browser`, Peek
   Drawer, or maximized `Terminal`). */
import { useCallback, useEffect, useSyncExternalStore } from 'react'

import {
  profileModulesOf, redirectForDisabledView, showsHostBuildSetting, type ProfileView,
} from '~/features/profile'
import type { HostBuildMode, ProfileSummary } from '~/shared/api'
import { useProfileSummary } from '~/shared/profiles-store'

import type { WorkspaceSurface } from './workspace-mode-model'

export type ConfigureProfileInput = (ProfileSummary & {
  hostBuildEnabled?: boolean
  hostBuildMode?: HostBuildMode
}) | null | undefined

const lastSettingsByProfile = new Map<string, ProfileView>()
const expandedByProfile = new Map<string, boolean>()
const listeners = new Set<() => void>()

function notify(): void {
  for (const fn of listeners) fn()
}

function subscribe(fn: () => void): () => void {
  listeners.add(fn)
  return () => { listeners.delete(fn) }
}

/** Returns the remembered Profile Settings section for `id`, if any. */
export function lastProfileSettings(id: string): ProfileView | undefined {
  return lastSettingsByProfile.get(id)
}

/** True when profile `id` is currently in Full-Screen Profile Settings mode. */
export function isProfileSettingsExpanded(id: string): boolean {
  return expandedByProfile.get(id) === true
}

/** Updates whether profile `id`'s Profile Settings panel is expanded full-screen (`true`) or docked as a drawer (`false`). */
export function setProfileSettingsExpanded(id: string, expanded: boolean): void {
  const prev = expandedByProfile.get(id) === true
  if (prev === expanded) return
  if (expanded) expandedByProfile.set(id, true)
  else expandedByProfile.delete(id)
  notify()
}

/** Removes remembered Profile Settings state when a profile is deleted. */
export function forgetProfileSettings(id: string): void {
  lastSettingsByProfile.delete(id)
  if (expandedByProfile.delete(id)) notify()
}

/** Drops remembered Profile Settings state for any profile id no longer in `validIds`. */
export function pruneProfileSettings(validIds: ReadonlySet<string>): void {
  for (const id of lastSettingsByProfile.keys()) {
    if (!validIds.has(id)) lastSettingsByProfile.delete(id)
  }
  let changed = false
  for (const id of expandedByProfile.keys()) {
    if (!validIds.has(id)) {
      expandedByProfile.delete(id)
      changed = true
    }
  }
  if (changed) notify()
}

/** True when `view` is a Profile Settings section accessible for `profile`. */
export function isAccessibleSettingsView(
  view: ProfileView | null | undefined,
  profile?: ConfigureProfileInput,
): view is Exclude<ProfileView, 'overview'> {
  if (!view || view === 'overview') return false
  if (!profile) return true
  const modules = profileModulesOf(profile)
  if (redirectForDisabledView(view, modules, profile.browserCap === 'noLayer') !== null) return false
  if (view === 'ports' && profile.location !== 'local' && profile.runtimeMode !== 'direct_host') return false
  if (view === 'host-build' && !showsHostBuildSetting(profile)) return false
  return true
}

/** Resolves the destination `ProfileView` when clicking `Configure`. */
export function resolveConfigureView({
  configuring,
  view,
  surface,
  lastSection,
  profile,
}: {
  configuring: boolean
  view: ProfileView | null
  surface: WorkspaceSurface
  lastSection?: ProfileView
  profile?: ConfigureProfileInput
}): ProfileView {
  if (configuring) return 'overview'
  if (surface === 'browser' && isAccessibleSettingsView('browser', profile)) return 'browser'
  if (isAccessibleSettingsView(view, profile)) return view
  if (isAccessibleSettingsView(lastSection, profile)) return lastSection
  return 'network'
}

export function useProfileConfigure(
  profile: string | null,
  view: ProfileView | null,
  surface: WorkspaceSurface,
  terminalMaximized: boolean,
  showView: (id: string, next: ProfileView, opts?: { replace?: boolean }) => void,
  showHub: (id: string) => void,
) {
  const summary = useProfileSummary(profile ?? '')
  const settingsExpanded = useSyncExternalStore(
    subscribe,
    () => (profile ? isProfileSettingsExpanded(profile) : false),
    () => false,
  )

  useEffect(() => {
    if (profile && view && view !== 'overview') lastSettingsByProfile.set(profile, view)
  }, [profile, view])

  const configuring = profile !== null
    && !terminalMaximized
    && surface === 'hub'
    && view !== null
    && view !== 'overview'
    && settingsExpanded

  const toggleConfigure = useCallback((id: string) => {
    const next = resolveConfigureView({
      configuring,
      view,
      surface,
      lastSection: lastSettingsByProfile.get(id),
      profile: summary,
    })
    if (configuring) {
      setProfileSettingsExpanded(id, false)
      showView(id, 'overview')
      return
    }
    setProfileSettingsExpanded(id, true)
    showHub(id)
    showView(id, next)
  }, [configuring, showHub, showView, summary, surface, view])

  /** Opens the expanded settings right at `next` (a top bar popover's button);
   *  a section the profile does not have falls back to Network. */
  const openSettingsAt = useCallback((id: string, next: ProfileView) => {
    setProfileSettingsExpanded(id, true)
    showHub(id)
    showView(id, isAccessibleSettingsView(next, summary) ? next : 'network')
  }, [showHub, showView, summary])

  return { configuring, settingsExpanded, toggleConfigure, openSettingsAt }
}
