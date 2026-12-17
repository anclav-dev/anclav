/* The views of a profile's page (its sections, one at a time; its terminals
   and files are panes of the right panel), and the one last open per profile
   (remembered in this browser, a view preference).
   `resources`, `processes`, `journal`, and `agents` remain accepted as
   backward-compatible deep-links that map into `system` or `providers` (or
   `modules` while AI agents are off). */
import { STORAGE_KEYS, readStored, writeStoredJson } from '~/shared/storage'

export type ProfileView =
  | 'overview'
  | 'providers'
  | 'network'
  | 'system'
  | 'ports'
  | 'host-build'
  | 'projects'
  | 'resources'
  | 'processes'
  | 'journal'
  | 'modules'
  | 'agents'
  | 'browser'
  | 'device'
  | 'vault'

export const PROFILE_VIEWS: readonly ProfileView[] = [
  'overview', 'providers', 'network', 'system', 'ports', 'host-build', 'projects',
  'resources', 'processes', 'journal', 'modules', 'agents', 'browser', 'device', 'vault',
]

export function isProfileView(v: string | undefined): v is ProfileView {
  return (PROFILE_VIEWS as readonly string[]).includes(v ?? '')
}

/** Wide catalog/table sections use `max-w-4xl`; focused settings panels use `max-w-3xl`. */
export function isWideProfileSettingsView(view: ProfileView): boolean {
  return view === 'providers'
    || view === 'browser'
    || view === 'modules'
    || view === 'network'
    || view === 'agents'
    || view === 'journal'
}

/** Maps the current view to the highlighted sidebar item:
 *  - `resources` / `processes` highlight `system`
 *  - `journal` highlights `providers` (when agents enabled)
 *  - active modules (`browser`, `device`, `vault`) highlight directly at level 1
 *  - `agents` (the old deep-link) highlights AI agents' own section. */
export function sidebarViewOf(
  view: ProfileView | null,
  modules?: { agentsEnabled?: boolean; browserEnabled?: boolean; personaEnabled?: boolean; vaultEnabled?: boolean },
): ProfileView | null {
  if (view === 'resources' || view === 'processes') return 'system'
  if (view === 'journal') return modules?.agentsEnabled === false ? 'overview' : 'providers'
  if (view === 'agents') return modules?.agentsEnabled === false ? 'modules' : 'providers'
  if (view === 'browser') return modules?.browserEnabled ? 'browser' : 'modules'
  if (view === 'device') return modules?.personaEnabled ? 'device' : 'modules'
  if (view === 'vault') return modules?.vaultEnabled ? 'vault' : 'modules'
  return view
}

function remembered(): Record<string, string> {
  try {
    const data = JSON.parse(readStored(STORAGE_KEYS.profileViews) ?? '{}') as unknown
    return data && typeof data === 'object' && !Array.isArray(data) ? data as Record<string, string> : {}
  } catch {
    return {}
  }
}

/** The view last open for the profile; its overview at first. */
export function rememberedView(id: string): ProfileView {
  const v = remembered()[id]
  return isProfileView(v) ? v : 'overview'
}

export function rememberView(id: string, view: ProfileView): void {
  writeStoredJson(STORAGE_KEYS.profileViews, { ...remembered(), [id]: view })
}
