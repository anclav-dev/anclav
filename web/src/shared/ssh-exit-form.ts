/* Pure form state, TOFU host-key confirmation transitions, validation, and
   `ExitInput` payload builder for native SSH proxy exits (ADR 0034). Shared by
   Profile -> Network (`SshExitRows`) and New Profile (`NewProfileSshBox`). */
import type {
  ExitInput, ExitView, ProbedSshHostKeyView, ProxyNames, ServerSshPrefillView,
} from '~/shared/api'

export const DEFAULT_SSH_PORT = 22

export type SshExitFormState = {
  host: string
  port: string
  user: string
  privateKey: string
  passphrase: string
  clearPassphrase: boolean
  names: ProxyNames
  fromServerId: string | null
  fromServerName: string | null
  keySourceLabel: string | null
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
    passphrase: '',
    clearPassphrase: false,
    names: 'proxy',
    fromServerId: null,
    fromServerName: null,
    keySourceLabel: null,
    hostKey: '',
    fingerprint: '',
    trustedForHost: '',
    probed: null,
  }
}

export function sshExitFormOf(exit?: ExitView): SshExitFormState {
  if (exit?.kind !== 'ssh' || !exit.ssh) return emptySshExitForm()
  return {
    host: exit.ssh.host,
    port: String(exit.ssh.port),
    user: exit.ssh.user,
    privateKey: '',
    passphrase: '',
    clearPassphrase: false,
    names: exit.ssh.names,
    fromServerId: null,
    fromServerName: null,
    keySourceLabel: null,
    hostKey: exit.ssh.hostKey,
    fingerprint: exit.ssh.fingerprint,
    trustedForHost: sshEndpointKey(exit.ssh.host, exit.ssh.port),
    probed: null,
  }
}

function invalidateHostKeyIfChanged(form: SshExitFormState, nextHost: string, nextPort: string): SshExitFormState {
  const nextEndpoint = sshEndpointKey(nextHost, nextPort)
  const changed = nextEndpoint !== form.trustedForHost
  return {
    ...form,
    host: nextHost,
    port: nextPort,
    probed: null,
    ...(changed ? { hostKey: '', fingerprint: '', trustedForHost: '' } : {}),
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

/** Updates manually entered private key and clears any saved-server key reference. */
export function updateSshPrivateKey(form: SshExitFormState, privateKey: string): SshExitFormState {
  return {
    ...form,
    privateKey,
    fromServerId: null,
    fromServerName: null,
    keySourceLabel: null,
  }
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
    host: prefill.host,
    port: String(prefill.port),
    user: prefill.user,
    privateKey: '',
    passphrase: '',
    clearPassphrase: false,
    fromServerId: prefill.serverId,
    fromServerName: serverName,
    keySourceLabel: prefill.keySourceLabel,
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
  if (form.privateKey.trim() !== '' || form.fromServerId !== null) return false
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
  const hasKey = Boolean(form.privateKey.trim() || form.fromServerId || keepsSavedSshKey(form, saved))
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
  return !sameSshHost(form.host, saved.ssh.host)
    || parseSshPort(form.port) !== saved.ssh.port
    || form.user.trim() !== saved.ssh.user
    || form.hostKey.trim() !== saved.ssh.hostKey
    || form.names !== saved.ssh.names
    || form.privateKey.trim() !== ''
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
  if (form.fromServerId) {
    input.fromServerId = form.fromServerId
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
