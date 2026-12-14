/* Canonical profile module and preset-mode predicates shared across the app,
   profile pages, dashboard, and New Profile dialog. */

export type ProfileModulesState = {
  agentsEnabled: boolean
  browserEnabled: boolean
  personaEnabled: boolean
  vaultEnabled?: boolean
}

export type ProfileModeInput = {
  agentsEnabled?: boolean
  personaEnabled?: boolean
  vaultEnabled?: boolean
  components?: readonly string[]
  browserCap?: string
  projects?: number
} | null | undefined

/** Canonical check for whether the AI agents module is active on a profile. */
export function isAgentsEnabled(p?: { agentsEnabled?: boolean } | null): boolean {
  return p?.agentsEnabled !== false
}

/** Canonical check for whether the Isolated Browser module is active on a profile. */
export function isBrowserEnabled(p?: { components?: readonly string[]; browserCap?: string } | null): boolean {
  return p?.components
    ? p.components.includes('browser')
    : (p?.browserCap === 'ready' || p?.browserCap === 'needsRestart')
}

/** Canonical check for whether Device Identity (hardware/OS persona) is active. */
export function isPersonaEnabled(p?: { personaEnabled?: boolean } | null): boolean {
  return p?.personaEnabled === true
}

/** Canonical check for whether Profile Vault is active on a profile. */
export function isVaultEnabled(p?: { vaultEnabled?: boolean } | null): boolean {
  return p?.vaultEnabled === true
}

/** Extracts active module flags from a profile summary or detail. */
export function profileModulesOf(p?: ProfileModeInput): ProfileModulesState {
  return {
    agentsEnabled: isAgentsEnabled(p),
    browserEnabled: isBrowserEnabled(p),
    personaEnabled: isPersonaEnabled(p),
    vaultEnabled: isVaultEnabled(p),
  }
}

/** True for browser-focused profiles (e.g. Private Browser): Browser is on and AI agents are off. */
export function isBrowserOnlyProfile(p?: ProfileModeInput): boolean {
  const m = profileModulesOf(p)
  return !m.agentsEnabled && m.browserEnabled
}

/** Projects and Connect show for AI Agent and Clean Linux profiles, and for
 *  browser-only profiles only once synced projects already exist. */
export function showsProjectsAndConnect(p?: ProfileModeInput): boolean {
  return !isBrowserOnlyProfile(p) || (p?.projects ?? 0) > 0
}
