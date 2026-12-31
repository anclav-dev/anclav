/* Pure form state, TOFU host-key confirmation transitions, validation, and
   `ExitInput` payload builder for native SSH proxy exits (ADR 0034). Shared by
   Profile -> Network (`SshExitRows`) and New Profile (`NewProfileSshBox`). */
import {
  CoreError, type ExitInput, type ExitView, type PickedSshKey, type ProbedSshHostKeyView, type ProxyNames,
  type ServerSshPrefillView,
} from '~/shared/api'

export const DEFAULT_SSH_PORT = 22

export type SshExitFormState = SshEndpointForm & {
  jump?: SshEndpointForm
  suppliedKey?: string
}

type SshEndpointForm = {
  host: string
  port: string
  user: string
  /** A key pasted here (the page holds it only until it is saved). */
  privateKey: string
  /** A key picked from a file: kept in Rust, here only its token and name. */
  pickedKey: PickedSshKey | null
  passphrase: string
  clearPassphrase: boolean
  names: ProxyNames
  fromServerId: string | null
  fromServerName: string | null
  /** Pinned / trusted OpenSSH public host key (`<type> <base64>`). */
  hostKey: string
  /** SHA-256 fingerprint of `hostKey` for display. */
  fingerprint: string
  /** Normalized `host:port` that `hostKey` was verified/pinned for. */
  trustedForHost: string
  /** Freshly probed host key awaiting explicit user confirmation. */
  probed: ProbedSshHostKeyView | null
}

/** Parses a decimal TCP port string in `1..=65535`; returns `null` if invalid. */
export function parseSshPort(raw: string): number | null {
  const trimmed = raw.trim()
  if (!/^\d{1,5}$/.test(trimmed)) return null
  const value = Number.parseInt(trimmed, 10)
  return value >= 1 && value <= 65535 ? value : null
}

/** Canonical lowercase `host:port` identity used to bind host-key trust to one endpoint. */
export function sshEndpointKey(host: string, port: number | string): string {
  const trimmedHost = host.trim().toLowerCase()
  const parsedPort = typeof port === 'number'
    ? (Number.isInteger(port) && port >= 1 && port <= 65535 ? port : null)
    : parseSshPort(port)
  if (!trimmedHost || parsedPort === null) return ''
  return `${trimmedHost}:${parsedPort}`
}

export function emptySshExitForm(): SshExitFormState {
  return {
    host: '',
    port: String(DEFAULT_SSH_PORT),
    user: '',
    privateKey: '',
    pickedKey: null,
    passphrase: '',
    clearPassphrase: false,
    names: 'proxy',
    fromServerId: null,
    fromServerName: null,
    hostKey: '',
    fingerprint: '',
    trustedForHost: '',
    probed: null,
  }
}

export function sshExitFormOf(exit?: ExitView): SshExitFormState {
  if (exit?.kind !== 'ssh' || !exit.ssh) return emptySshExitForm()
  return {
    ...(exit.ssh.jump ? { jump: sshExitFormOf(savedJump(exit)) } : {}),
    host: exit.ssh.host,
    port: String(exit.ssh.port),
    user: exit.ssh.user,
    privateKey: '',
    pickedKey: null,
    passphrase: '',
    clearPassphrase: false,
    names: exit.ssh.names,
    fromServerId: null,
    fromServerName: null,
    hostKey: exit.ssh.hostKey,
    fingerprint: exit.ssh.fingerprint,
    trustedForHost: sshEndpointKey(exit.ssh.host, exit.ssh.port),
    probed: null,
  }
}

function invalidateHostKeyIfChanged(form: SshExitFormState, nextHost: string, nextPort: string): SshExitFormState {
  const nextEndpoint = sshEndpointKey(nextHost, nextPort)
  const changed = nextEndpoint !== form.trustedForHost
  const endpointEdited = nextHost !== form.host || nextPort !== form.port
  return {
    ...form,
    host: nextHost,
    port: nextPort,
    probed: null,
    ...(changed ? { hostKey: '', fingerprint: '', trustedForHost: '' } : {}),
    ...(endpointEdited ? { fromServerId: null, fromServerName: null, suppliedKey: undefined } : {}),
  }
}

/** Updates host and invalidates any previous host-key verification when endpoint changes. */
export function updateSshHost(form: SshExitFormState, host: string): SshExitFormState {
  return invalidateHostKeyIfChanged(form, host, form.port)
}

/** Updates port and invalidates any previous host-key verification when endpoint changes. */
export function updateSshPort(form: SshExitFormState, port: string): SshExitFormState {
  return invalidateHostKeyIfChanged(form, form.host, port)
}

/** Updates user and clears any saved-server prefill binding when the user changes. */
export function updateSshUser(form: SshExitFormState, user: string): SshExitFormState {
  if (user === form.user) return form
  return {
    ...form,
    user,
    fromServerId: null,
    fromServerName: null,
  }
}

/** Updates manually entered private key and clears any saved-server or picked key. */
export function updateSshPrivateKey(form: SshExitFormState, privateKey: string): SshExitFormState {
  return {
    ...form,
    privateKey,
    pickedKey: null,
    fromServerId: null,
    fromServerName: null,
  }
}

/** The key picked from a file is no longer kept by the app (it expired): the
 *  person picks the file again. */
export function isExpiredKeyPick(err: unknown): boolean {
  return err instanceof CoreError && err.code === 'sshExit' && err.params.why === 'keyFileExpired'
}

/** The form without an expired key pick, so it asks for a key again. */
export function withoutKeyPick(form: SshExitFormState): SshExitFormState {
  if (form.jump?.pickedKey) return { ...form, pickedKey: null, jump: withoutKeyPick(form.jump) }
  return form.pickedKey ? { ...form, pickedKey: null } : form
}

/** Uses a key picked from a file (kept in Rust) instead of a pasted or server key. */
export function withSshKeyFile(form: SshExitFormState, picked: PickedSshKey): SshExitFormState {
  return { ...updateSshPrivateKey(form, ''), pickedKey: picked }
}

/** Applies public connection metadata prefilled from a saved remote server. */
export function applyServerPrefill(
  form: SshExitFormState,
  prefill: ServerSshPrefillView,
  serverName: string,
): SshExitFormState {
  const hasPinnedKey = Boolean(prefill.hostKey?.trim() && prefill.fingerprint?.trim())
  return {
    ...form,
    jump: undefined,
    suppliedKey: undefined,
    host: prefill.host,
    port: String(prefill.port),
    user: prefill.user,
    privateKey: '',
    pickedKey: null,
    passphrase: '',
    clearPassphrase: false,
    fromServerId: prefill.serverId,
    fromServerName: serverName,
    hostKey: hasPinnedKey ? (prefill.hostKey ?? '') : '',
    fingerprint: hasPinnedKey ? (prefill.fingerprint ?? '') : '',
    trustedForHost: hasPinnedKey ? sshEndpointKey(prefill.host, prefill.port) : '',
    probed: null,
  }
}

/** Records a probed host key; requires explicit TOFU trust unless it already matches the pinned key.
 *  `probedFor` is the `host:port` the probe was sent to: an answer that arrives
 *  after the endpoint changed is dropped, so one host's key never lands on another. */
export function applyProbedHostKey(
  form: SshExitFormState,
  probed: ProbedSshHostKeyView,
  probedFor: string,
): { form: SshExitFormState; alreadyMatched: boolean } {
  const currentKey = sshEndpointKey(form.host, form.port)
  if (!probedFor || probedFor !== currentKey) return { form, alreadyMatched: false }
  if (form.hostKey && probed.hostKey === form.hostKey && form.trustedForHost === currentKey) {
    return { form: { ...form, probed: null }, alreadyMatched: true }
  }
  return { form: { ...form, probed }, alreadyMatched: false }
}

/** Commits explicit user confirmation of the freshly probed host key. */
export function trustProbedHostKey(form: SshExitFormState): SshExitFormState {
  if (!form.probed) return form
  return {
    ...form,
    hostKey: form.probed.hostKey,
    fingerprint: form.probed.fingerprint,
    trustedForHost: sshEndpointKey(form.host, form.port),
    probed: null,
  }
}

/** True when editing an existing saved SSH exit without changing host, port, or user and without replacing the key. */
export function keepsSavedSshKey(form: SshExitFormState, saved?: ExitView): boolean {
  if (saved?.kind !== 'ssh' || !saved.ssh) return false
  if (form.privateKey.trim() !== '' || form.pickedKey !== null || form.fromServerId !== null) return false
  return sameSshHost(form.host, saved.ssh.host)
    && parseSshPort(form.port) === saved.ssh.port
    && form.user.trim() === saved.ssh.user
}

/** Host names compare case-insensitively, as DNS and the backend treat them. */
function sameSshHost(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

/** True when an existing saved SSH exit has a stored passphrase that will remain untouched. */
export function keepsSavedSshPassphrase(form: SshExitFormState, saved?: ExitView): boolean {
  return keepsSavedSshKey(form, saved)
    && Boolean(saved?.ssh?.hasPassphrase)
    && form.passphrase === ''
    && !form.clearPassphrase
}

/** True only when a pinned host key matches the current `host:port` and no unconfirmed probe is pending. */
export function isSshHostKeyVerified(form: SshExitFormState): boolean {
  const endpointKey = sshEndpointKey(form.host, form.port)
  return Boolean(endpointKey && form.hostKey.trim() && form.probed === null && form.trustedForHost === endpointKey)
}

/** True when all required fields, host-key TOFU verification, and key source are satisfied. */
export function isSshExitFormValid(form: SshExitFormState, saved?: ExitView): boolean {
  if (form.jump && (form.fromServerId || form.jump.fromServerId
    || !isSshExitFormValid(form.jump, savedJump(saved)))) return false
  const hasKey = Boolean(form.privateKey.trim() || form.pickedKey || form.fromServerId || keepsSavedSshKey(form, saved))
  return Boolean(
    form.host.trim()
    && parseSshPort(form.port) !== null
    && form.user.trim()
    && isSshHostKeyVerified(form)
    && hasKey,
  )
}

/** True when saving would change the profile's stored SSH exit configuration. */
export function isSshExitFormDirty(form: SshExitFormState, saved?: ExitView): boolean {
  if (saved?.kind !== 'ssh' || !saved.ssh) return true
  if (Boolean(form.jump) !== Boolean(saved.ssh.jump)) return true
  if (form.jump && isSshExitFormDirty(form.jump, savedJump(saved))) return true
  return !sameSshHost(form.host, saved.ssh.host)
    || parseSshPort(form.port) !== saved.ssh.port
    || form.user.trim() !== saved.ssh.user
    || form.hostKey.trim() !== saved.ssh.hostKey
    || form.names !== saved.ssh.names
    || form.privateKey.trim() !== ''
    || form.pickedKey !== null
    || form.fromServerId !== null
    || form.passphrase !== ''
    || form.clearPassphrase
}

/** Builds the `ExitInput` IPC payload for `api.setExit`, or `null` if the form is incomplete/unverified. */
export function buildSshExitInput(form: SshExitFormState, saved?: ExitView): ExitInput | null {
  if (!isSshExitFormValid(form, saved)) return null
  const port = parseSshPort(form.port)
  if (port === null) return null
  const input: ExitInput = {
    kind: 'ssh',
    host: form.host.trim(),
    port,
    user: form.user.trim(),
    hostKey: form.hostKey.trim(),
    names: form.names,
  }
  if (form.jump) {
    const jump = jumpForProbe(form, saved)
    if (!jump) return null
    input.jump = jump
  }
  if (form.fromServerId) {
    input.fromServerId = form.fromServerId
  } else if (form.pickedKey) {
    input.privateKeyToken = form.pickedKey.token
  } else if (form.privateKey.trim()) {
    input.privateKey = form.privateKey.trim()
  }
  if (form.passphrase !== '') {
    input.passphrase = form.passphrase
  } else if (form.clearPassphrase) {
    input.clearPassphrase = true
  }
  return input
}

export function savedJump(saved?: ExitView): ExitView | undefined {
  const ssh = saved?.ssh?.jump
  return ssh ? { kind: 'ssh', hasPassword: false, ssh: { ...ssh, names: 'proxy' } } : undefined
}

/** A probe must wait for the jump credentials and pin. Never fall back to a direct probe. */
export function jumpForProbe(form: SshExitFormState, saved?: ExitView): ExitInput['jump'] | null {
  if (!form.jump) return undefined
  const input = buildSshExitInput(form.jump, savedJump(saved))
  if (!input) return null
  const { host, user, port, hostKey, privateKey, privateKeyToken, passphrase, clearPassphrase } = input
  if (!host || !user || !hostKey) return null
  return { host, user, port, hostKey, privateKey, privateKeyToken, passphrase, clearPassphrase }
}

/** Invalidates target and jump host-key trust when the probe origin changes (local vs server). */
export function clearSshHostKeyTrust(form: SshExitFormState): SshExitFormState {
  const reset = (ep: SshEndpointForm): SshEndpointForm => ({
    ...ep,
    hostKey: '',
    fingerprint: '',
    trustedForHost: '',
    probed: null,
  })
  return {
    ...reset(form),
    suppliedKey: undefined,
    ...(form.jump ? { jump: reset(form.jump) } : {}),
  }
}

export function changeJump(form: SshExitFormState, jump?: SshExitFormState): SshExitFormState {
  const prev = form.jump
  const same = prev && jump && sshEndpointKey(prev.host, prev.port) === sshEndpointKey(jump.host, jump.port)
    && prev.hostKey === jump.hostKey
  return { ...form, jump, ...(same ? {} : { suppliedKey: undefined, trustedForHost: '', hostKey: '', fingerprint: '', probed: null }) }
}

export function changeTargetKey(form: SshExitFormState, suppliedKey: string): SshExitFormState {
  return { ...form, suppliedKey, trustedForHost: '', hostKey: '', fingerprint: '', probed: null }
}

/** One of the person's servers, kept with a route, that a host-key probe from
 *  this computer was refused for: the way out is to take that server itself. */
export type RoutedServer = { id: string; name: string }

export function routedServerOf(e: unknown): RoutedServer | null {
  return e instanceof CoreError && e.code === 'sshExitRouted' && e.params.server
    ? { id: e.params.server, name: e.params.name ?? '' }
    : null
}
