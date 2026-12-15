/* The browser preview's servers: one that passed its check, one without KVM
   behind a proxy, kept in memory. */
import type {
  DiscoveredSshHostView, ExitView, PickedWireGuardView, RouteInput, ServerRestartNotice, ServerView, ServersApi,
} from './api-types'
import { CoreError } from './core-errors'

const FACTS = {
  os: 'Linux', kernel: '6.12.48', kernelVersion: '6.12.48', supportsCpuSpoof: false,
  freeGib: 180, systemdUser: true, gocryptfs: false, swap: false, part: null,
}
const SAMPLE_WG = { endpoint: 'vpn.example.net:51820', address: '10.66.0.2/32' }
const pendingWg = new Map<string, { endpoint: string; address: string }>()

function routeViewOf(route: RouteInput): ExitView {
  if (route.kind === 'wireguard') {
    const picked = pendingWg.get(route.token)
    if (!picked) throw new CoreError({ kind: 'invalid', code: 'serverValue', params: { why: 'wireguardMissing' } })
    pendingWg.delete(route.token)
    return { kind: 'wireguard', endpoint: picked.endpoint, address: picked.address, hasPassword: false }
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
    health: { state: 'checked', hop: null, reason: null, facts: { ...FACTS, machine: 'aarch64', kvm: 'usable', part: '0.2.2' }, problems: [] },
    usable: true, installable: true, hostKey: 'ssh-ed25519 SHA256:3pWzD9Qh1Xr6kq0vT8yLmN2sF4bG7cJ5aE1uR9oPiVs',
  },
  {
    id: '7a7a7a7a7a7a7a7a', name: 'hetzner-vps', host: '203.0.113.7', port: 2222, user: 'agent', isRoot: false, profiles: ['Hetzner VPS'],
    defaultMode: 'direct_host', supportsMicroVm: false, supportsDirectHost: true, hasDirectProfile: true, directProblems: [],
    ownKey: null, publicKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPreviewKeyOnlyForTheBrowserPreview0',
    route: { kind: 'socks5', endpoint: '127.0.0.1:9050', hasPassword: false, names: 'proxy' }, autoStart: true,
    health: { state: 'checked', hop: null, reason: null, facts: { ...FACTS, machine: 'x86_64', kvm: 'missing', part: '0.2.2' }, problems: ['noKvm'] },
    usable: true, installable: true,
  },
  {
    id: '8b8b8b8b8b8b8b8b', name: 'do-vps-free', host: '198.51.100.42', port: 22, user: 'deploy', isRoot: false, profiles: [],
    defaultMode: 'direct_host', supportsMicroVm: false, supportsDirectHost: true, hasDirectProfile: false, directProblems: [],
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: { state: 'checked', hop: null, reason: null, facts: { ...FACTS, machine: 'x86_64', kvm: 'missing', part: '0.2.2' }, problems: ['noKvm'] },
    usable: true, installable: true,
  },
]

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

export function previewServersApi(later: <T>(value: T) => Promise<T>): ServersApi {
  return {
    listServers: () => later(servers),
    discoverSshServers: () => later(SAMPLE_DISCOVERED.filter(d =>
      !servers.some(s => s.port === d.port && s.host.toLowerCase() === d.host.toLowerCase()),
    )),
    ownKeys: () => later(['id_ed25519', 'work_ed25519']),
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
      return later(added)
    },
    checkServer: id => later(change(id, {})),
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
      const facts = s.health.facts ? { ...s.health.facts, part: '0.1.0' } : null
      return later(change(id, { health: { ...s.health, facts } }))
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
