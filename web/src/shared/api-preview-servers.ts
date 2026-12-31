/* The browser preview's servers: one that passed its check, one without KVM
   behind a proxy, kept in memory. */
import type {
  DiscoveredSshHostView, ExitInput, ExitView, PickedWireGuardView, ProfileConnectPhase,
  ProfileConnectStep, ProfileServerInfo, RouteInput, ServerRestartNotice, ServerView, ServersApi,
  SshExitApi, UpdateServer,
} from './api-types'
import { CoreError } from './core-errors'
import { previewSavedProxy } from './api-preview-proxies'

const PREVIEW_PART_LATEST = '0.3.9'
const FACTS = {
  os: 'Linux', kernel: '6.12.48', kernelVersion: '6.12.48', supportsCpuIdentity: false,
  freeGib: 180, diskUsedBytes: 76_000_000_000, diskTotalBytes: 256_000_000_000, diskFreeBytes: 180_000_000_000,
  systemdUser: true, gocryptfs: false, swap: false, part: null,
}
const SAMPLE_WG = { endpoint: 'vpn.example.net:51820', address: '10.66.0.2/32' }
const MOCK_SSH_HOST_KEY = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMockPreviewKey00000000000000000000000000'
const MOCK_SSH_FINGERPRINT = 'SHA256:MockPreviewEd25519HostKeyFingerprint42'
const pendingWg = new Map<string, { endpoint: string; address: string }>()

/** Converts a preview `setExit` input into the stored `ExitView` so preview mode works interactively. */
export function previewExitViewOf(input: ExitInput, prev?: ExitView): ExitView {
  if (input.kind === 'none' || input.kind === 'system') return { kind: input.kind, hasPassword: false }
  if (input.kind === 'tor') return { kind: 'tor', hasPassword: false, bridges: input.bridges ?? [] }
  if (input.kind === 'ssh') {
    const prevSsh = prev?.kind === 'ssh' ? prev.ssh : undefined
    const hasPassphrase = input.clearPassphrase ? false : Boolean(input.passphrase || prevSsh?.hasPassphrase)
    const hostKey = input.hostKey?.trim() || prevSsh?.hostKey || MOCK_SSH_HOST_KEY
    const fingerprint = hostKey === prevSsh?.hostKey ? prevSsh.fingerprint : MOCK_SSH_FINGERPRINT
    const jumpView = input.jump
      ? previewExitViewOf(
          { ...input.jump, kind: 'ssh' },
          prevSsh?.jump ? { kind: 'ssh', hasPassword: false, ssh: { ...prevSsh.jump, names: 'proxy' } } : undefined,
        ).ssh
      : undefined
    const jump = jumpView
      ? { host: jumpView.host, port: jumpView.port, user: jumpView.user, hostKey: jumpView.hostKey, fingerprint: jumpView.fingerprint, hasPassphrase: jumpView.hasPassphrase }
      : undefined
    return {
      kind: 'ssh',
      hasPassword: false,
      ssh: {
        ...(jump ? { jump } : {}),
        host: input.host?.trim() || prevSsh?.host || '',
        port: input.port ?? prevSsh?.port ?? 22,
        user: input.user?.trim() || prevSsh?.user || '',
        hostKey,
        fingerprint,
        names: input.names ?? prevSsh?.names ?? 'proxy',
        hasPassphrase,
      },
    }
  }
  const keepsPassword = Boolean(prev?.hasPassword && (input.user ?? '') === (prev.user ?? ''))
  return {
    kind: input.kind,
    endpoint: input.endpoint,
    user: input.user || undefined,
    hasPassword: Boolean(input.password) || keepsPassword,
    names: input.names ?? 'proxy',
  }
}

function routeViewOf(route: RouteInput): ExitView {
  if (route.kind === 'wireguard') {
    const picked = pendingWg.get(route.token)
    if (!picked) throw new CoreError({ kind: 'invalid', code: 'serverValue', params: { why: 'wireguardMissing' } })
    pendingWg.delete(route.token)
    return { kind: 'wireguard', endpoint: picked.endpoint, address: picked.address, hasPassword: false }
  }
  if (route.kind === 'server') return { kind: 'none', hasPassword: false }
  if (route.kind === 'saved') {
    const saved = previewSavedProxy(route.proxyId)
    if (!saved) throw new CoreError({ kind: 'notFound', code: 'proxyNotFound', params: {} })
    return { kind: saved.kind, endpoint: saved.endpoint, user: saved.user, hasPassword: saved.hasPassword }
  }
  return { kind: route.kind, endpoint: route.endpoint, user: route.user, hasPassword: Boolean(route.password) }
}

let restarts: ServerRestartNotice[] = []
const restartListeners = new Set<(notices: ServerRestartNotice[]) => void>()

function emitRestarts() {
  for (const listener of restartListeners) listener(restarts)
}

let servers: ServerView[] = [
  {
    id: '3f9c0a1b2c3d4e5f', name: 'home-box', host: 'box.example.net', port: 22, user: 'deploy', isRoot: false, profiles: [],
    defaultMode: 'micro_vm', supportsMicroVm: true, supportsDirectHost: true, hasDirectProfile: false, directProblems: [],
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: { state: 'checked', hop: null, reason: null, facts: { ...FACTS, machine: 'aarch64', kvm: 'usable', part: PREVIEW_PART_LATEST }, problems: [] },
    usable: true, installable: true, partUpdate: null, hostKey: 'ssh-ed25519 SHA256:3pWzD9Qh1Xr6kq0vT8yLmN2sF4bG7cJ5aE1uR9oPiVs',
  },
  {
    id: '7a7a7a7a7a7a7a7a', name: 'hetzner-vps', host: '203.0.113.7', port: 2222, user: 'agent', isRoot: false, profiles: ['Hetzner VPS'],
    defaultMode: 'direct_host', supportsMicroVm: false, supportsDirectHost: true, hasDirectProfile: true, directProblems: [],
    ownKey: null, publicKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPreviewKeyOnlyForTheBrowserPreview0',
    route: { kind: 'socks5', endpoint: '127.0.0.1:9050', hasPassword: false, names: 'proxy' }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null,
      facts: {
        ...FACTS, machine: 'x86_64', kvm: 'missing', freeGib: 54,
        diskUsedBytes: 26_400_000_000, diskTotalBytes: 80_000_000_000, diskFreeBytes: 53_600_000_000,
        part: '0.3.8',
      },
      problems: ['noKvm'],
    },
    usable: true, installable: true, partUpdate: PREVIEW_PART_LATEST,
  },
  {
    id: '8b8b8b8b8b8b8b8b', name: 'do-vps-free', host: '198.51.100.42', port: 22, user: 'deploy', isRoot: false, profiles: [],
    defaultMode: 'direct_host', supportsMicroVm: false, supportsDirectHost: true, hasDirectProfile: false, directProblems: [],
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null,
      facts: {
        ...FACTS, machine: 'x86_64', kvm: 'missing', freeGib: 42,
        diskUsedBytes: 8_200_000_000, diskTotalBytes: 50_000_000_000, diskFreeBytes: 41_800_000_000,
        part: PREVIEW_PART_LATEST,
      },
      problems: ['noKvm'],
    },
    usable: true, installable: true, partUpdate: null,
  },
]

const connectListeners = new Set<(step: ProfileConnectStep) => void>()

export function onPreviewConnectStep(listener: (step: ProfileConnectStep) => void): () => void {
  connectListeners.add(listener)
  return () => { connectListeners.delete(listener) }
}

function emitConnect(profileId: string, phase: ProfileConnectPhase): void {
  for (const listener of connectListeners) listener({ profileId, phase })
}

export function schedulePreviewConnect(profileId: string, kind: 'open' | 'start'): void {
  emitConnect(profileId, 'connecting')
  if (kind === 'open') {
    setTimeout(() => emitConnect(profileId, 'loading_status'), 260)
    setTimeout(() => emitConnect(profileId, 'ready'), 580)
  } else {
    setTimeout(() => emitConnect(profileId, 'checking_part'), 300)
    setTimeout(() => emitConnect(profileId, 'starting'), 650)
    setTimeout(() => emitConnect(profileId, 'forwarding'), 1100)
    setTimeout(() => emitConnect(profileId, 'ready'), 1480)
  }
}

export function previewServerInfoFor(serverName?: string): ProfileServerInfo {
  if (!serverName) return {}
  const srv = servers.find(s => s.name === serverName)
  if (!srv) return {}
  const f = srv.health.facts
  return {
    serverId: srv.id,
    ...(f?.diskUsedBytes != null ? { serverDiskUsedBytes: f.diskUsedBytes } : {}),
    ...(f?.diskTotalBytes != null ? { serverDiskTotalBytes: f.diskTotalBytes } : {}),
    ...(f?.diskFreeBytes != null ? { serverDiskFreeBytes: f.diskFreeBytes } : {}),
    ...(srv.partUpdate ? { serverPartUpdate: srv.partUpdate } : {}),
    ...(f?.part ? { serverPartInstalled: f.part } : {}),
    serverInstallable: srv.installable,
  }
}

function find(id: string): ServerView {
  const s = servers.find(x => x.id === id)
  if (!s) throw new CoreError({ kind: 'notFound', code: 'serverNotFound' })
  return s
}

function change(id: string, next: Partial<ServerView>): ServerView {
  const changed = { ...find(id), ...next }
  servers = servers.map(s => (s.id === id ? changed : s))
  return changed
}

const SAMPLE_DISCOVERED: DiscoveredSshHostView[] = [
  { alias: 'hetzner-eu', host: '198.51.100.24', port: 22, user: 'deploy' },
  { alias: 'gpu-node', host: '198.51.100.88', port: 2222, user: null },
]

function applyServerUpdate(id: string, input: UpdateServer): ServerView {
  const prev = find(id)
  const hostOrPortChanged = prev.host !== input.host || prev.port !== input.port
  const connectionChanged = hostOrPortChanged || prev.user !== input.user || input.key.kind !== 'keep'
  const ownKey = input.key.kind === 'keep'
    ? prev.ownKey
    : input.key.kind === 'own'
      ? input.key.name
      : null
  const publicKey = input.key.kind === 'keep'
    ? prev.publicKey
    : input.key.kind === 'own'
      ? null
      : 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIRotatedPreviewKey'
  return change(id, {
    name: input.name || input.host,
    host: input.host,
    port: input.port,
    user: input.user,
    isRoot: input.user === 'root',
    ownKey,
    publicKey,
    ...(hostOrPortChanged ? { hostKey: undefined } : {}),
    ...(connectionChanged ? {
      health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
      defaultMode: undefined,
      supportsMicroVm: undefined,
      supportsDirectHost: undefined,
      directProblems: undefined,
      usable: false,
      installable: false,
    } : {}),
  })
}

const PREVIEW_SERVER_FINGERPRINT = 'SHA256:q1Lr8XyZ0bN4cV7mK2pT9sW3dF6gH5jA8eU1iO0yRtE'

/** Servers added with a new key that the preview's server does not take yet. */
const keyless = new Set<string>()

function applyServerCheck(id: string): ServerView {
  if (keyless.has(id)) {
    return change(id, {
      health: { state: 'unreachable', hop: 'server', refusal: 'keyRefused', reason: null, facts: null, problems: [] },
      usable: false,
      installable: false,
      hostKey: find(id).hostKey ?? `ssh-ed25519 ${PREVIEW_SERVER_FINGERPRINT}`,
    })
  }
  const s = find(id)
  const facts = s.health.facts ?? { ...FACTS, machine: 'aarch64', kvm: 'usable', part: null }
  return change(id, {
    health: { state: 'checked', hop: null, reason: null, facts, problems: s.health.problems },
    supportsMicroVm: s.supportsMicroVm ?? true,
    supportsDirectHost: s.supportsDirectHost ?? true,
    directProblems: s.directProblems ?? [],
    usable: true,
    installable: true,
  })
}

export function previewServersApi(later: <T>(value: T) => Promise<T>): ServersApi {
  return {
    listServers: () => later(servers),
    discoverSshServers: () => later(SAMPLE_DISCOVERED.filter(d =>
      !servers.some(s => s.port === d.port && s.host.toLowerCase() === d.host.toLowerCase()),
    )),
    ownKeys: () => later(['id_ed25519', 'work_ed25519']),
    ownKeyInfos: () => later([
      { name: 'id_ed25519', kind: 'ssh-ed25519', fingerprint: 'SHA256:Zr3m0Qk8vB2nX5cL9tY7wH1sD4fG6jP0aE2uI8oKqWe', comment: 'me@laptop', passphrase: false },
      { name: 'work_ed25519', kind: 'ssh-ed25519', fingerprint: 'SHA256:Ab4d9Lk1mN7qR2sT5vW8xY0zC3eF6gH9jK2lP5oU8iE', comment: '', passphrase: true },
    ]),
    addServer: input => {
      const added: ServerView = {
        id: Math.random().toString(16).slice(2, 18).padEnd(16, '0'), name: input.name || input.host,
        host: input.host, port: input.port, user: input.user, isRoot: input.user === 'root', profiles: [],
        ownKey: input.ownKey,
        publicKey: input.ownKey ? null : 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINewPreviewKey',
        route: routeViewOf(input.route),
        autoStart: true, health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] }, usable: false,
        installable: false,
      }
      servers = [...servers, added]
      if (!input.ownKey) keyless.add(added.id)
      return later(added)
    },
    updateServer: (id, input) => later(applyServerUpdate(id, input)),
    checkServer: id => later(applyServerCheck(id)),
    confirmServerHostKey: (id, fingerprint) => {
      if (!find(id).hostKey?.endsWith(fingerprint)) {
        return Promise.reject(new CoreError({ kind: 'failed', code: 'serverKeySetup', params: { name: find(id).name, why: 'hostKeyUnconfirmed' } }))
      }
      return later(change(id, { hostKeyConfirmed: true }))
    },
    addServerKey: id => {
      keyless.delete(id)
      return later(applyServerCheck(id))
    },
    removeServer: id => {
      servers = servers.filter(s => s.id !== id)
      const next = restarts.filter(n => n.serverId !== id)
      if (next.length !== restarts.length) {
        restarts = next
        emitRestarts()
      }
      return later(undefined)
    },
    setServerAutoStart: (id, on) => later(change(id, { autoStart: on })),
    setServerRoute: (id, route) => later(change(id, {
      route: routeViewOf(route),
      via: route.kind === 'server' ? route.serverId : null,
      health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] }, usable: false,
      installable: false,
    })),
    pickServerWireguard: () => {
      const token = Math.random().toString(16).slice(2, 18).padEnd(16, '0')
      pendingWg.set(token, SAMPLE_WG)
      const picked: PickedWireGuardView = { token, ...SAMPLE_WG }
      return later(picked)
    },
    parseWireguardText: () => {
      const token = Math.random().toString(16).slice(2, 18).padEnd(16, '0')
      pendingWg.set(token, SAMPLE_WG)
      return later({ token, ...SAMPLE_WG })
    },
    chooseServerWireguard: id => later(change(id, {
      route: { kind: 'wireguard', endpoint: SAMPLE_WG.endpoint, address: SAMPLE_WG.address, hasPassword: false },
      health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] }, usable: false,
      installable: false,
    })),
    installServer: id => {
      const s = find(id)
      const facts = s.health.facts ? { ...s.health.facts, part: PREVIEW_PART_LATEST } : null
      return later(change(id, { health: { ...s.health, facts }, partUpdate: null }))
    },
    uninstallServer: id => {
      const s = find(id)
      const facts = s.health.facts ? { ...s.health.facts, part: null } : null
      return later(change(id, { health: { ...s.health, facts } }))
    },
    setupServerUser: id => {
      const s = find(id)
      const facts = s.health.facts ?? { ...FACTS, machine: 'aarch64' as const, kvm: 'usable' as const }
      return later(change(id, {
        user: 'anclav',
        isRoot: false,
        health: { state: 'checked', hop: null, reason: null, facts, problems: [] },
        usable: true,
        installable: true,
      }))
    },
    turnOffServerSwap: id => {
      const s = find(id)
      if (!s.isRoot) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'serverNeedsRoot', params: { name: s.name } }))
      }
      const facts = s.health.facts ? { ...s.health.facts, swap: false } : null
      return later({ server: change(id, { health: { ...s.health, facts } }), partitions: ['/dev/vdb1'] })
    },
    onServerInstall: () => () => {},
    serverRestarts: () => later(restarts),
    startServerWanted: serverId => {
      restarts = restarts.filter(n => n.serverId !== serverId)
      emitRestarts()
      return later(restarts)
    },
    dismissServerRestart: serverId => {
      restarts = restarts.filter(n => n.serverId !== serverId)
      emitRestarts()
      return later(restarts)
    },
    onServerRestarts: listener => {
      restartListeners.add(listener)
      return () => { restartListeners.delete(listener) }
    },
  }
}

export function previewSshExitApi(later: <T>(value: T) => Promise<T>): SshExitApi {
  return {
    probeSshExitHostKey(host, port, from) {
      if (!host.trim() || port < 1 || port > 65535) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'proxyAddress' }))
      }
      if (from?.suppliedKey !== undefined) {
        const [keyType, keyData] = from.suppliedKey.trim().split(/\s+/)
        if (!keyType || !keyData) {
          return Promise.reject(new CoreError({ kind: 'invalid', code: 'sshExit', params: { why: 'hostKey' } }))
        }
        return later({ keyType, hostKey: `${keyType} ${keyData}`, fingerprint: MOCK_SSH_FINGERPRINT })
      }
      return later({ keyType: 'ssh-ed25519', hostKey: MOCK_SSH_HOST_KEY, fingerprint: MOCK_SSH_FINGERPRINT })
    },
    pickSshExitKeyFile: () => later({ token: 'preview-ssh-key', label: 'id_ed25519' }),
    serverSshExitPrefill(serverId) {
      const s = find(serverId)
      const fp = s.hostKey?.includes('SHA256:') ? s.hostKey.split(' ').pop() : MOCK_SSH_FINGERPRINT
      return later({
        serverId: s.id,
        host: s.host,
        port: s.port,
        user: s.user,
        hostKey: MOCK_SSH_HOST_KEY,
        fingerprint: fp ?? MOCK_SSH_FINGERPRINT,
      })
    },
  }
}
