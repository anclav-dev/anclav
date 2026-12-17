/* Pure types, quick-start presets, resource clamping, and template/profile
   conversion helpers for «New profile» (`NewProfileDialog.tsx`). */
import type {
  BrowserOs, BrowserSettingsView, ProfileDetail, ProfileTemplateView, Resources, SavedProxyView, ServerView, Sizes,
  TemplateExitKind,
} from '~/shared/api'
import { recommendedResources } from '~/shared/device-sizes'
import { t, tn } from '~/shared/i18n'
import { isAgentsEnabled, isPersonaEnabled, isVaultEnabled } from '~/shared/profile-modes'
import { roundedSizeWords } from '~/shared/size-words'

export type Place = 'here' | 'server'
/** `'none'`, `'system'`, `'tor'`, `'new-proxy'`, `'ssh'`, `'wireguard'`, or `'proxy:<savedProxyId>'`. */
export type ExitChoice = 'none' | 'system' | 'tor' | 'new-proxy' | 'ssh' | 'wireguard' | `proxy:${string}`
export type QuickPresetId = 'ai-agent' | 'private-browser' | 'clean-linux'

export type QuickPreset = {
  id: QuickPresetId
  agentsEnabled: boolean
  browserEnabled: boolean
  personaEnabled: boolean
  vaultEnabled: boolean
  browserOs: BrowserOs
  browserMatchDevice: boolean
}

export const QUICK_PRESETS: readonly QuickPreset[] = [
  { id: 'ai-agent', agentsEnabled: true, browserEnabled: true, personaEnabled: false, vaultEnabled: false, browserOs: 'linux', browserMatchDevice: false },
  { id: 'private-browser', agentsEnabled: false, browserEnabled: true, personaEnabled: true, vaultEnabled: true, browserOs: 'linux', browserMatchDevice: true },
  { id: 'clean-linux', agentsEnabled: false, browserEnabled: false, personaEnabled: false, vaultEnabled: false, browserOs: 'linux', browserMatchDevice: false },
]

/** Concise one-line summary of active optional modules for the collapsed row. */
export function modulesSummary(opts: {
  agentsEnabled: boolean
  browserEnabled: boolean
  personaEnabled: boolean
  vaultEnabled: boolean
}): string {
  const active: string[] = []
  if (opts.agentsEnabled) active.push(t('AI Agents'))
  if (opts.browserEnabled) active.push(t('Browser'))
  if (opts.personaEnabled) active.push(t('Device'))
  if (opts.vaultEnabled) active.push(t('Vault'))
  return active.length > 0 ? active.join(' · ') : t('None')
}

export type NewProfileDraft = {
  place: Place
  server: string
  encryptDisk: boolean
  exitChoice: ExitChoice
  resources: Resources | null
  agentsEnabled: boolean
  browserEnabled: boolean
  browserOs: BrowserOs
  browserMatchDevice: boolean
  personaEnabled: boolean
  vaultEnabled: boolean
  cpuKey: string | null
}

/** Synthesizes safe `Sizes` bounds from `DrawnDevice` (even if a test omits `sizes`). */
export function fallbackSizes(maxCores: number, maxMemoryMib: number, diskMib: number): Sizes {
  const base: Sizes = {
    maxCores,
    minMemoryMib: 512,
    maxMemoryMib,
    comfortableMemoryMib: Math.max(512, Math.floor(maxMemoryMib * 0.75)),
    minDiskMib: 8 * 1024,
    comfortableDiskMib: Math.max(diskMib, 128 * 1024),
    maxDiskMib: Math.max(diskMib, 512 * 1024),
  }
  return { ...base, recommended: recommendedResources(base) }
}

/** Caps comfortable free disk to 90% of a remote server's probed free space. */
export function sizesForServer(sizes: Sizes, freeGib?: number | null): Sizes {
  if (!freeGib || freeGib <= 0) return sizes
  const comfortable = Math.floor(freeGib * 1024 * 0.9)
  const next: Sizes = {
    ...sizes,
    comfortableDiskMib: Math.min(sizes.comfortableDiskMib, comfortable),
  }
  return { ...next, recommended: recommendedResources(next) }
}

/** Clamps resource values to host limits so a template or copied profile always fits. */
export function clampResources(resources: Resources, sizes: Sizes): Resources {
  return {
    cores: Math.max(1, Math.min(resources.cores, sizes.maxCores)),
    memoryMib: Math.max(sizes.minMemoryMib, Math.min(resources.memoryMib, sizes.maxMemoryMib)),
    diskMib: Math.max(sizes.minDiskMib, Math.min(resources.diskMib, sizes.maxDiskMib)),
  }
}

export function sameResources(a: Resources, b: Resources): boolean {
  return a.cores === b.cores && a.memoryMib === b.memoryMib && a.diskMib === b.diskMib
}

/** Compact one-line summary of real VM hardware (`4 GB · 4 cores · 64 GB`). */
export function hardwareSpecsLine(r: Resources): string {
  return `${roundedSizeWords(r.memoryMib)} · ${tn(r.cores, { one: '{n} core', other: '{n} cores' })} · ${roundedSizeWords(r.diskMib)}`
}

export function hardwareRowSummary(r: Resources, isAuto: boolean): string {
  const specs = hardwareSpecsLine(r)
  return isAuto ? t('Auto ({specs})', { specs }) : specs
}

export function exitToTemplate(choice: ExitChoice): { exitKind: TemplateExitKind; savedProxyId: string | null } {
  if (choice === 'system') return { exitKind: 'system', savedProxyId: null }
  if (choice === 'tor') return { exitKind: 'tor', savedProxyId: null }
  if (choice.startsWith('proxy:')) return { exitKind: 'saved', savedProxyId: choice.slice('proxy:'.length) }
  return { exitKind: 'none', savedProxyId: null }
}

export function templateToExit(
  exitKind: TemplateExitKind,
  savedProxyId: string | undefined,
  proxies: readonly SavedProxyView[],
): ExitChoice {
  if (exitKind === 'system') return 'system'
  if (exitKind === 'tor') return 'tor'
  if (exitKind === 'saved' && savedProxyId && proxies.some(p => p.id === savedProxyId)) {
    return `proxy:${savedProxyId}`
  }
  return 'none'
}

export function draftFromTemplate(
  tpl: ProfileTemplateView,
  servers: readonly ServerView[],
  proxies: readonly SavedProxyView[],
  sizes: Sizes,
): NewProfileDraft {
  const srv = tpl.serverId ? servers.find(s => s.id === tpl.serverId) : undefined
  const place: Place = srv ? 'server' : 'here'
  const canEncrypt = place === 'here' || srv?.health.facts?.gocryptfs === true
  return {
    place,
    server: srv?.id ?? servers[0]?.id ?? '',
    encryptDisk: Boolean(canEncrypt && tpl.encrypted),
    exitChoice: templateToExit(tpl.exitKind, tpl.savedProxyId, proxies),
    resources: clampResources(tpl.resources, sizes),
    agentsEnabled: tpl.agentsEnabled,
    browserEnabled: tpl.browserEnabled,
    browserOs: tpl.browserOs ?? 'linux',
    browserMatchDevice: tpl.browserMatchDevice,
    personaEnabled: tpl.personaEnabled,
    vaultEnabled: Boolean(tpl.vaultEnabled),
    cpuKey: null,
  }
}

/** True only when the source profile's browser actually uses Auto Linux with
 *  `auto_geo` enabled and no custom identity/place/noise/screen overrides that
 *  `matchBrowserDevice` would overwrite. */
export function isBrowserMatchedToDevice(browser: BrowserSettingsView | null): boolean {
  if (!browser) return false
  const s = browser.settings
  const screenValid = browser.choices.screens.length === 0
    || browser.choices.screens.some(([w, h]) => w === s.width && h === s.height)
  return (
    s.os === 'auto'
    && s.auto_geo
    && s.languages === 'auto'
    && s.timezone === 'auto'
    && s.geolocation === 'auto'
    && s.webrtc === 'auto'
    && s.cores === 'auto'
    && s.webgl === 'auto'
    && s.fonts === 'auto'
    && s.media === 'auto'
    && s.voices === 'auto'
    && s.noise.canvas
    && s.noise.audio
    && s.noise.text
    && screenValid
  )
}

export function draftFromProfile(
  detail: ProfileDetail,
  browser: BrowserSettingsView | null,
  servers: readonly ServerView[],
  proxies: readonly SavedProxyView[],
  sizes: Sizes,
): NewProfileDraft {
  const srv = detail.location === 'server' && detail.serverName
    ? servers.find(s => s.name === detail.serverName)
    : undefined
  const place: Place = srv ? 'server' : 'here'
  const canEncrypt = place === 'here' || srv?.health.facts?.gocryptfs === true
  const exitChoice: ExitChoice = detail.exitView.kind === 'system'
    ? 'system'
    : detail.exitView.kind === 'tor'
      ? 'tor'
      : detail.exitView.savedProxyId && proxies.some(p => p.id === detail.exitView.savedProxyId)
        ? `proxy:${detail.exitView.savedProxyId}`
        : 'none'
  const browserEnabled = detail.components.includes('browser')
  const osSetting = browser?.settings.os
  const browserOs: BrowserOs = osSetting && osSetting !== 'auto' ? osSetting.custom : 'linux'
  const browserMatchDevice = browserEnabled && isBrowserMatchedToDevice(browser)
  const personaEnabled = isPersonaEnabled(detail)
  return {
    place,
    server: srv?.id ?? servers[0]?.id ?? '',
    encryptDisk: Boolean(canEncrypt && detail.encrypted),
    exitChoice,
    resources: clampResources(detail.resources, sizes),
    agentsEnabled: isAgentsEnabled(detail),
    browserEnabled,
    browserOs,
    browserMatchDevice,
    personaEnabled,
    vaultEnabled: isVaultEnabled(detail),
    cpuKey: personaEnabled ? detail.device.cpu : null,
  }
}

/** A Direct VPS profile runs as the server's login user: root is allowed, with a warning. */
export function runsAsRoot(server: ServerView | undefined, isDirectHost: boolean): boolean {
  return isDirectHost && Boolean(server?.isRoot)
}
