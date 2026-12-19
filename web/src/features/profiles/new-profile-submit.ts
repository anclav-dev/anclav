/* Sequential profile creation & post-create wiring for «New profile». */
import {
  api, CoreError, errorMessage, type BrowserOs, type DrawnDevice, type ExitInput, type PickedWireGuardView,
  type ProfileSummary, type ProxyProtocolChoice, type Resources, type ServerMode,
} from '~/shared/api'
import { showInProfileBrowser } from '~/shared/browser-pages'
import { queueDirectBrowserAutoInstall } from '~/shared/direct-browser-setup'
import { isAgentsEnabled, isBrowserOnlyProfile } from '~/shared/profile-modes'
import { resolveProxyLine } from '~/shared/proxy-protocol'
import { startMachineWithCheck } from '~/shared/start-resources'
import { showError } from '~/shared/ui/error-toast'

import type { ExitChoice, Place } from './new-profile-model'

export type CreatedProfileView = 'overview' | 'providers'

export type CreatedProfileMeta = {
  start: boolean
  view: CreatedProfileView
  profile: ProfileSummary
}

/** Destination profile view after creating a profile with or without auto-start. */
export function postCreateView(created: ProfileSummary, start: boolean): CreatedProfileView {
  if (!start || isBrowserOnlyProfile(created)) return 'overview'
  return isAgentsEnabled(created) ? 'providers' : 'overview'
}

/** Starts a newly created profile according to its preset: Private Browser
 *  opens the isolated browser directly (`browser_open` ensures the VM runs),
 *  while AI Agent and Clean Linux start the machine non-blocking. */
export function launchCreatedProfile(created: ProfileSummary): void {
  if (created.runtimeMode === 'direct_host') {
    void startMachineWithCheck(created.id).catch(showError)
    if (isBrowserOnlyProfile(created)) showInProfileBrowser(created.id)
    return
  }
  if (isBrowserOnlyProfile(created)) {
    showInProfileBrowser(created.id)
    return
  }
  void startMachineWithCheck(created.id).catch(showError)
}

/** Wraps errors from inline proxy parsing/saving so they route to the network field. */
export class NetworkStepError extends Error {
  readonly original: unknown
  constructor(original: unknown) {
    super(errorMessage(original))
    this.original = original
  }
}

/** Thrown internally when «New profile» closes/reopens while an async probe is in flight. */
export class SubmitCancelledError extends Error {
  constructor() {
    super('profile creation cancelled')
  }
}

export function isNetworkSubmitError(err: unknown): boolean {
  if (err instanceof NetworkStepError) return true
  return err instanceof CoreError && (err.code === 'wireGuard' || err.code === 'sshExit')
}

async function applyCreatedExit(
  profileId: string,
  initialExit: ProfileSummary['exit'],
  savedProxyId: string | null,
  typedExit: ExitInput | null,
): Promise<ProfileSummary['exit']> {
  try {
    if (savedProxyId) {
      const updated = await api.bindSavedProxy(profileId, savedProxyId)
      return updated?.exit ?? initialExit
    }
    if (typedExit) {
      const updated = await api.setExit(profileId, typedExit)
      return updated?.exit ?? typedExit.kind
    }
    return initialExit
  } catch (e: unknown) {
    // Never leave (or start) an offline profile the person did not ask for:
    // drop it and keep the dialog open on the network field.
    await api.deleteProfile(profileId).catch(() => {})
    throw new NetworkStepError(e)
  }
}

export async function submitNewProfile(opts: {
  name: string
  drawn: DrawnDevice
  resources: Resources
  exitChoice: ExitChoice
  proxyLine: string
  proxyProtocol?: ProxyProtocolChoice
  pickedWg: PickedWireGuardView | null
  sshExit?: ExitInput | null
  place: Place
  server: string
  runtimeMode?: ServerMode | null
  folder: string
  encrypted: boolean
  installBrowser: boolean
  browserOs: BrowserOs
  browserMatchDevice: boolean
  personaEnabled: boolean
  agentsEnabled: boolean
  vaultEnabled: boolean
  cpuKey: string | null
  shouldAbort?: () => boolean
  onCommitStart?: () => void
}): Promise<ProfileSummary> {
  // Read an inline pasted proxy line BEFORE creating the profile so an invalid
  // line fails cleanly without creating an empty profile. It is saved only
  // once the profile exists, the way a profile's exit is saved (`setExit`):
  // a failed profile never touches the Proxy Library.
  const savedProxyId: string | null = opts.exitChoice.startsWith('proxy:')
    ? opts.exitChoice.slice('proxy:'.length)
    : null
  let pastedProxy: ExitInput | null = null
  if (opts.exitChoice === 'new-proxy') {
    try {
      const resolved = await resolveProxyLine(opts.proxyLine, opts.proxyProtocol ?? 'auto')
      if (opts.shouldAbort?.()) throw new SubmitCancelledError()
      pastedProxy = {
        kind: resolved.kind,
        endpoint: resolved.endpoint,
        user: resolved.user ?? '',
        password: resolved.password ?? '',
      }
    } catch (e: unknown) {
      if (e instanceof SubmitCancelledError) throw e
      throw new NetworkStepError(e)
    }
  }
  if (opts.shouldAbort?.()) throw new SubmitCancelledError()
  opts.onCommitStart?.()
  const wgToken = opts.exitChoice === 'wireguard' ? (opts.pickedWg?.token ?? null) : null
  const created = await api.createProfile(
    opts.name,
    opts.drawn.device,
    opts.resources,
    opts.exitChoice === 'system' ? 'system' : opts.exitChoice === 'tor' ? 'tor' : 'none',
    opts.place === 'server' ? opts.server : null,
    opts.folder || null,
    opts.encrypted,
    opts.personaEnabled,
    opts.agentsEnabled,
    wgToken,
    opts.vaultEnabled,
    opts.place === 'server' ? (opts.runtimeMode ?? null) : null,
  )
  const typedExit = opts.exitChoice === 'ssh' ? (opts.sshExit ?? null) : pastedProxy
  const exitKind = await applyCreatedExit(created.id, created.exit, savedProxyId, typedExit)
  if (opts.personaEnabled && opts.cpuKey && opts.cpuKey !== opts.drawn.view.cpu) {
    try {
      await api.updateDevice(created.id, { cpu: opts.cpuKey })
    } catch (e: unknown) {
      showError(e)
    }
  }
  let browserCap = created.browserCap
  if (opts.installBrowser) {
    try {
      const updated = await api.setBrowserInstalled(created.id, true, false)
      browserCap = updated?.browserCap ?? (opts.place !== 'server' ? 'ready' : created.browserCap)
      if ((updated?.runtimeMode ?? created.runtimeMode ?? opts.runtimeMode) === 'direct_host') {
        queueDirectBrowserAutoInstall(created.id)
      }
      if (opts.browserMatchDevice) {
        await api.matchBrowserDevice(created.id, true)
      } else if (opts.browserOs !== 'linux') {
        await api.changeBrowser(created.id, { setting: 'os', value: { custom: opts.browserOs } })
      }
    } catch (e: unknown) {
      showError(e)
    }
  }
  return {
    ...created,
    exit: exitKind,
    agentsEnabled: opts.agentsEnabled,
    personaEnabled: opts.personaEnabled,
    vaultEnabled: opts.vaultEnabled,
    browserCap,
  }
}
