/* Wave 2B UI tests: BrowserVaultPopover, ConnectionLog Block/Unblock,
   ProxyLibrarySection Remove failed, StartResourceHost lowRam/lowDisk recovery,
   WorkspaceTopBar Ports chip, McpSection 1-click install, SystemHealthDialog
   doctor + fixes, AddServerDialog auto-check/install, and server-problems. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StartResourceHost } from '../src/app/StartResourceHost.tsx'
import { WorkspacePortsChip } from '../src/app/WorkspacePortsChip.tsx'
import { BrowserVaultPopover } from '../src/features/browser/BrowserVaultPopover.tsx'
import { ConnectionLogSection } from '../src/features/profile/ConnectionLog.tsx'
import { AddServerDialog } from '../src/features/settings/components/AddServerDialog.tsx'
import { McpSection } from '../src/features/settings/components/McpSection.tsx'
import { ProxyLibrarySection } from '../src/features/settings/components/ProxyLibrarySection.tsx'
import { SystemHealthDialog } from '../src/features/settings/components/SystemHealthDialog.tsx'
import { serverProblemInfo } from '../src/features/settings/components/server-problems.ts'
import {
  api, type AppSettings, type DoctorReportView, type McpClientView,
  type ProfileDetail, type ProfileSummary, type SavedProxyView, type ServerView,
} from '../src/shared/api.ts'
import { clearSpotlight, peekSpotlight } from '../src/shared/lib/spotlight.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { confirmStartResources } from '../src/shared/start-resources.ts'
import { stopMachineAndWait } from '../src/shared/stop-and-wait.ts'

const saved = {
  listVaultEntries: api.listVaultEntries,
  vaultTotpCode: api.vaultTotpCode,
  copyVaultField: api.copyVaultField,
  browserPaste: api.browserPaste,
  listConnections: api.listConnections,
  onConnections: api.onConnections,
  changePresets: api.changePresets,
  listProxies: api.listProxies,
  deleteProxy: api.deleteProxy,
  onProxyCheck: api.onProxyCheck,
  listProfiles: api.listProfiles,
  getProfile: api.getProfile,
  onProfiles: api.onProfiles,
  checkStartResources: api.checkStartResources,
  stopMachine: api.stopMachine,
  clearHarnessCache: api.clearHarnessCache,
  removeOldImages: api.removeOldImages,
  onPorts: api.onPorts,
  openForwardedPort: api.openForwardedPort,
  listMcpClients: api.listMcpClients,
  installMcpClient: api.installMcpClient,
  uninstallMcpClient: api.uninstallMcpClient,
  appSettings: api.appSettings,
  runDoctor: api.runDoctor,
  setSshConfig: api.setSshConfig,
  ownKeys: api.ownKeys,
  addServer: api.addServer,
  checkServer: api.checkServer,
  installServer: api.installServer,
}

afterEach(() => {
  Object.assign(api, saved)
  clearSpotlight()
  window.location.hash = ''
})

function stubProfile(id: string, state: ProfileSummary['state']): ProfileSummary {
  return {
    id, name: id, state, exit: 'system', location: 'local',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready',
  }
}

function stubSettings(): AppSettings {
  return {
    image: null,
    oldImages: { count: 1, bytes: 1024, removeOnImport: true },
    idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
    updateHarnesses: true,
    menuBarIcon: true,
    toolAskAlert: 'notify',
    ssh: { writeConfig: true, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
    mcpEnabled: true,
    mcpCliPath: '/usr/local/bin/anclav',
    privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
    about: { version: '0.1.0', build: 'test' },
  }
}

describe('Wave 2B: BrowserVaultPopover', () => {
  it('filters entries, copies user/pass/TOTP, renders live TOTP, and pastes directly via RFB', async () => {
    const copied: Array<[string, string, string]> = []
    const pasted: Array<[string, string, string]> = []
    let browserPasteCalls = 0
    let focused = 0
    const origPasteVault = api.pasteVaultFieldToBrowser
    api.listVaultEntries = async () => [
      { id: 'e1', label: 'GitHub', username: 'alice@example.com', url: 'https://github.com', hasSecret: true, hasTotp: true, hasNotes: false, updatedAtUnix: 1 },
      { id: 'e2', label: 'Stripe', username: 'billing', url: 'https://stripe.com', hasSecret: true, hasTotp: false, hasNotes: false, updatedAtUnix: 1 },
    ]
    api.vaultTotpCode = async () => ({ code: '482913', remainingSecs: 22, period: 30 })
    api.copyVaultField = async (pid, eid, field) => { copied.push([pid, eid, field]) }
    api.browserPaste = async () => { browserPasteCalls += 1; return 'should-never-read' }
    api.pasteVaultFieldToBrowser = async (pid, eid, field) => { pasted.push([pid, eid, field]) }

    try {
      renderUi(h(BrowserVaultPopover, { profileId: 'work', onFocusBrowser: () => { focused += 1 } }))
      await userClick(screen.getByRole('button', { name: 'Vault' }))

      assert.ok(await screen.findByText('GitHub'))
      assert.ok(screen.getByText('Stripe'))
      assert.ok(await screen.findByText('482 913'))

      await act(async () => {
        fireEvent.change(screen.getByLabelText('Filter vault entries'), { target: { value: 'github' } })
      })
      assert.ok(screen.getByText('GitHub'))
      assert.equal(screen.queryByText('Stripe'), null)

      await userClick(screen.getByRole('button', { name: 'Copy user' }))
      await userClick(screen.getByRole('button', { name: 'Copy pass' }))
      await userClick(screen.getByRole('button', { name: 'Copy TOTP' }))
      await userClick(screen.getByRole('button', { name: 'Paste pass' }))

      await waitFor(() => assert.deepEqual(pasted, [['work', 'e1', 'secret']]))
      assert.ok(focused >= 1)
      assert.equal(browserPasteCalls, 0)
      assert.deepEqual(copied, [
        ['work', 'e1', 'username'],
        ['work', 'e1', 'secret'],
        ['work', 'e1', 'totp'],
      ])
    } finally {
      api.pasteVaultFieldToBrowser = origPasteVault
    }
  })
})

describe('Wave 2B: 1-click network, proxy, resource, and port actions', () => {
  it('blocks and unblocks a host directly from ConnectionLog', async () => {
    const changes: unknown[] = []
    api.listConnections = async () => [
      { at: 1700000000, host: 'telemetry.example.com', port: 443, bytes: 1024, verdict: 'allowed' },
    ]
    api.onConnections = () => () => {}
    api.changePresets = async (_id, list) => {
      changes.push(list)
      return { id: 'work' } as ProfileDetail
    }

    renderUi(h(ConnectionLogSection, { profileId: 'work', blockedHosts: [] }))
    const blockBtn = await screen.findByRole('button', { name: 'Block' })
    await userClick(blockBtn)
    const unblockBtn = await screen.findByRole('button', { name: 'Unblock' })
    await userClick(unblockBtn)
    await screen.findByRole('button', { name: 'Block' })

    assert.deepEqual(changes, [
      [{ kind: 'block', host: 'telemetry.example.com' }],
      [{ kind: 'unblock', host: 'telemetry.example.com' }],
    ])
  })

  it('removes all failed proxies in 1 click from ProxyLibrarySection', async () => {
    const deleted: Array<[string, boolean]> = []
    const proxies: SavedProxyView[] = [
      { id: 'p-ok', kind: 'socks5', endpoint: '1.1.1.1:1080', hasPassword: false, names: 'proxy', profileCount: 0, profiles: [], lastCheck: { ok: true, rttMs: 40, checkedAt: 1 } },
      { id: 'p-bad1', kind: 'socks5', endpoint: '2.2.2.2:1080', hasPassword: false, names: 'proxy', profileCount: 0, profiles: [], lastCheck: { ok: false, rttMs: 0, why: 'refused', checkedAt: 1 } },
      { id: 'p-bad2', kind: 'http', endpoint: '3.3.3.3:8080', hasPassword: false, names: 'proxy', profileCount: 1, profiles: ['work'], lastCheck: { ok: false, rttMs: 0, why: 'timeout', checkedAt: 1 } },
    ]
    api.listProxies = async () => proxies
    api.onProxyCheck = () => () => {}
    api.deleteProxy = async (id, detach) => { deleted.push([id, detach]) }

    renderUi(h(ProxyLibrarySection))
    const btn = await screen.findByRole('button', { name: 'Remove failed (2)' })
    await userClick(btn)

    await waitFor(() => assert.equal(screen.queryByText('2.2.2.2:1080'), null))
    assert.equal(screen.queryByText('3.3.3.3:8080'), null)
    assert.ok(screen.getByText('1.1.1.1:1080'))
    assert.deepEqual(deleted, [['p-bad1', false], ['p-bad2', true]])
  })

  it('offers Stop other VMs & start on lowRam and Clear caches & start on lowDisk', async () => {
    const stopped: string[] = []
    let clearedHarness = 0
    let removedOld = 0
    api.listProfiles = async () => [stubProfile('target', 'stopped'), stubProfile('other-vm', 'running')]
    api.onProfiles = () => () => {}
    api.getProfile = async id => ({ ...stubProfile(id, 'stopped') } as unknown as ProfileDetail)
    api.stopMachine = async id => { stopped.push(id) }
    api.clearHarnessCache = async () => { clearedHarness += 1; return { count: 1, bytes: 100, settings: stubSettings() } }
    api.removeOldImages = async () => { removedOld += 1; return { bytes: 200, settings: stubSettings() } }

    refreshProfiles()
    renderUi(h(StartResourceHost))

    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{ code: 'lowRam', profileMib: 4096, runningVmsMib: 4096, projectedVmsMib: 8192, hostTotalMib: 8192 }],
    })
    const ramDecision = confirmStartResources('target')
    await userClick(await screen.findByRole('button', { name: 'Stop other VMs & start' }))
    assert.equal(await ramDecision, true)
    assert.deepEqual(stopped, ['other-vm'])

    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{ code: 'lowDisk', freeMib: 2048, thresholdMib: 10240 }],
    })
    const diskDecision = confirmStartResources('target')
    await userClick(await screen.findByRole('button', { name: 'Clear caches & start' }))
    assert.equal(await diskDecision, true)
    assert.equal(clearedHarness, 1)
    assert.equal(removedOld, 1)
  })

  it('shows live Ports chip and opens forwarded port', async () => {
    const opened: Array<[string, number]> = []
    api.getProfile = async () => ({
      id: 'work', ports: [{ guestPort: 3000, process: 'vite', hostPort: 3000, pinned: false, listening: true }],
    } as unknown as ProfileDetail)
    api.onPorts = () => () => {}
    api.openForwardedPort = async (id, port) => { opened.push([id, port]); return port }

    renderUi(h(WorkspacePortsChip, { profileId: 'work' }))

    const chip = await screen.findByRole('button', { name: /^Forwarded ports: / })
    assert.ok(chip.textContent?.includes(':3000'))
    await userClick(chip)
    await userClick(await screen.findByRole('button', { name: 'Open' }))
    await waitFor(() => assert.deepEqual(opened, [['work', 3000]]))
  })
})

describe('Wave 2B: MCP 1-click, System Health Doctor, and AddServer', () => {
  it('installs and removes MCP clients in 1 click and folds Manual config', async () => {
    let clients: McpClientView[] = [
      { id: 'claude_desktop', title: 'Claude Desktop', detected: true, installed: false, configPath: '~/Library/Application Support/Claude/claude_desktop_config.json' },
      { id: 'cursor', title: 'Cursor', detected: true, installed: true, configPath: '~/.cursor/mcp.json' },
    ]
    const calls: string[] = []
    api.listMcpClients = async () => clients
    api.installMcpClient = async id => {
      calls.push(`install:${id}`)
      clients = clients.map(c => (c.id === id ? { ...c, installed: true } : c))
      return clients
    }
    api.uninstallMcpClient = async id => {
      calls.push(`uninstall:${id}`)
      clients = clients.map(c => (c.id === id ? { ...c, installed: false } : c))
      return clients
    }
    api.appSettings = async () => stubSettings()

    renderUi(h(McpSection, { enabled: false, cliPath: '/usr/local/bin/anclav', onChange: () => {} }))
    assert.ok(await screen.findByText('Claude Desktop'))
    assert.equal(screen.queryByRole('button', { name: 'Copy command' }), null)

    await userClick(screen.getByRole('button', { name: 'Install' }))
    await waitFor(() => assert.deepEqual(calls, ['install:claude_desktop']))

    const removeButtons = screen.getAllByRole('button', { name: 'Remove' })
    await userClick(removeButtons[1])
    await waitFor(() => assert.deepEqual(calls, ['install:claude_desktop', 'uninstall:cursor']))

    await userClick(screen.getByRole('button', { name: 'Manual config' }))
    assert.ok(await screen.findByRole('button', { name: 'Copy command' }))
  })

  it('renders doctor checks and executes 1-click fixes in SystemHealthDialog', async () => {
    let doctorRuns = 0
    let sshEnabled = false
    let cleared = 0
    const jumped: Array<[string, string]> = []
    api.runDoctor = async (): Promise<DoctorReportView> => {
      doctorRuns += 1
      return {
        ok: false,
        checks: [
          { id: 'guest_image', title: 'Guest image', status: 'fail', summary: 'missing image', detail: 'missing image', fixAction: 'download_image' },
          { id: 'ssh_config', title: 'SSH config', status: sshEnabled ? 'ok' : 'warn', summary: sshEnabled ? 'ok' : 'not enabled', detail: sshEnabled ? 'ok' : 'not enabled', fixAction: sshEnabled ? undefined : 'enable_ssh' },
          { id: 'disk_space', title: 'Disk space', status: 'warn', summary: 'cache large', detail: 'cache large', fixAction: 'clear_caches' },
        ],
      }
    }
    api.setSshConfig = async on => { sshEnabled = on; return stubSettings() }
    api.clearHarnessCache = async () => { cleared += 1; return { count: 1, bytes: 10, settings: stubSettings() } }

    renderUi(h(SystemHealthDialog, {
      open: true,
      onClose: () => {},
      onNavigate: (sec, target) => { jumped.push([sec, target]) },
    }))

    assert.ok(await screen.findByText('Guest image'))
    await userClick(screen.getByRole('button', { name: 'Enable SSH config' }))
    await waitFor(() => assert.equal(sshEnabled, true))
    assert.ok(doctorRuns >= 2)

    await userClick(screen.getByRole('button', { name: 'Clear caches' }))
    await waitFor(() => assert.equal(cleared, 1))

    await userClick(screen.getByRole('button', { name: 'Open Machines' }))
    assert.deepEqual(jumped, [['machines', 'settings:guest-image']])
    assert.equal(peekSpotlight(), 'settings:guest-image')
  })

  it('auto-checks ~/.ssh server, offers Install server part, and substitutes real server.user', async () => {
    const info = serverProblemInfo('kvmDenied', 'deploy')
    assert.equal(info.command, 'sudo usermod -aG kvm deploy')
    assert.equal(info.fix.includes('<user>'), false)
    assert.equal(serverProblemInfo('noLinger', 'ops').command, 'sudo loginctl enable-linger ops')
    for (const bad of ['root; rm -rf /', 'alice bob', '-dash', 'UPPER', '', 'a'.repeat(33)]) {
      assert.equal(serverProblemInfo('kvmDenied', bad).command, 'sudo usermod -aG kvm anclav')
    }

    let checkedId = ''
    let installedId = ''
    const baseServer = (checked: boolean, part: string | null): ServerView => ({
      id: 'srv-1', name: 'box', host: '203.0.113.10', port: 22, user: 'deploy', ownKey: 'id_ed25519',
      publicKey: null, hostKey: null, autoStart: false, isRoot: false, profiles: [],
      route: { kind: 'system', hasPassword: false },
      usable: Boolean(part), installable: checked,
      health: checked
        ? { state: 'checked', hop: null, reason: null, problems: [], facts: { os: 'Linux', kernel: '6.12', machine: 'aarch64', kvm: 'usable', systemdUser: true, linger: true, freeBytes: 20e9, swap: false, part } }
        : { state: 'unchecked', hop: null, reason: null, problems: [], facts: null },
    })

    api.ownKeys = async () => ['id_ed25519']
    api.addServer = async () => baseServer(false, null)
    api.checkServer = async id => { checkedId = id; return baseServer(true, null) }
    api.installServer = async id => { installedId = id; return baseServer(true, '0.1.0') }

    renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
    await screen.findByText('~/.ssh/id_ed25519')
    await act(async () => {
      fireEvent.change(screen.getByPlaceholderText('box.example.net'), { target: { value: '203.0.113.10' } })
      fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'deploy' } })
    })

    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.equal(checkedId, 'srv-1'))
    const installBtn = await screen.findByRole('button', { name: 'Install server part' })
    await userClick(installBtn)
    await waitFor(() => assert.equal(installedId, 'srv-1'))
  })

  it('stopMachineAndWait survives transient getProfile failures, respects AbortSignal, and StartResourceHost stays open on error', async () => {
    let emitProfiles: ((list: ProfileSummary[]) => void) | null = null
    api.onProfiles = fn => { emitProfiles = fn; return () => { emitProfiles = null } }
    api.stopMachine = async () => {}
    api.getProfile = async () => { throw new Error('transient ipc hiccup') }

    let resolved = false
    const wait = stopMachineAndWait('vm-1', 5000).then(() => { resolved = true })
    await new Promise(r => setTimeout(r, 20))
    assert.equal(resolved, false, 'transient getProfile error must not resolve as stopped')
    emitProfiles?.([stubProfile('vm-1', 'stopped')])
    await wait
    assert.equal(resolved, true)

    const ac = new AbortController()
    const abortedWait = stopMachineAndWait('vm-2', 5000, ac.signal)
    ac.abort()
    await assert.rejects(abortedWait, { name: 'AbortError' })

    api.clearHarnessCache = async () => { throw new Error('cache locked') }
    api.removeOldImages = async () => ({ bytes: 0, settings: stubSettings() })
    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{ code: 'lowDisk', freeMib: 1024, thresholdMib: 10240 }],
    })
    renderUi(h(StartResourceHost))
    let decision: boolean | null = null
    const pending = confirmStartResources('vm-1').then(v => { decision = v })
    await userClick(await screen.findByRole('button', { name: 'Clear caches & start' }))
    await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Clear caches & start' }) as HTMLButtonElement).disabled, false))
    assert.equal(decision, null, 'failed cache clear must not auto-proceed')
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await pending
    assert.equal(decision, false)
  })
})
