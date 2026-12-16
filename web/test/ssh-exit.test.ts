/* Native SSH Proxy exit (ADR 0034) tests:
   - Pure form state & TOFU transitions (`shared/ssh-exit-form.ts`)
   - Profile -> Network (`ExitSection` + `SshExitRows`)
   - New Profile (`NewProfileDialog` + `NewProfileSshBox`)
   - Local `127.0.0.1` proxy hint in `ProxyFields`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import {
  api, type AppSettings, type DrawnDevice, type ExitInput, type ExitView,
  type ProfileDetail, type ProfileSummary, type ServerView,
} from '../src/shared/api.ts'
import {
  applyProbedHostKey, applyServerPrefill, buildSshExitInput, emptySshExitForm,
  isSshExitFormDirty, isSshExitFormValid, isSshHostKeyVerified, keepsSavedSshKey,
  keepsSavedSshPassphrase, sshExitFormOf, trustProbedHostKey, updateSshHost,
  updateSshPort, updateSshPrivateKey,
} from '../src/shared/ssh-exit-form.ts'

const EP_A = '203.0.113.10:22'
const SAMPLE_KEY = '-----BEGIN OPENSSH PRIVATE KEY-----\nabc123\n-----END OPENSSH PRIVATE KEY-----'
const PROBED_A = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostAKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostAFingerprint01',
}
const PROBED_B = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostBKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostBFingerprint02',
}

const SAMPLE_SERVER: ServerView = {
  id: 'srv-jump-1',
  name: 'eu-jump',
  host: '203.0.113.10',
  port: 2222,
  user: 'ubuntu',
  isRoot: false,
  profiles: [],
  ownKey: 'id_ed25519',
  publicKey: null,
  route: { kind: 'system', hasPassword: false },
  autoStart: true,
  health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
  usable: true,
  installable: true,
  hostKey: 'ssh-ed25519 SHA256:HostAFingerprint01',
}

const DRAWN: DrawnDevice = {
  device: { hostname: 'debian-4f1c', user: 'sam' },
  resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
  view: {
    hostname: 'debian-4f1c', user: 'sam', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
    mac: '52:54:00:3a:91:7e', machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d', diskSerial: 'a3f9c2d17e5b40c8961f',
  },
  hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
  sizes: {
    maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
    minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    recommended: { cores: 4, memoryMib: 4096, diskMib: 131072 },
  },
  maxCores: 10, maxMemoryMib: 16384,
}

const APP_SETTINGS: AppSettings = {
  image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 2048, outdated: false, hasBrowser: true },
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
  updateHarnesses: true, menuBarIcon: true,
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

function sampleProfile(exitView: ExitView = { kind: 'none', hasPassword: false }): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    location: 'local',
    exit: exitView.kind,
    exitView,
    exitPin: { mode: 'off' },
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 },
    device: {
      hostname: 'dev', user: 'user', cpu: 'neoverse-n1', diskSerial: 'DISK1',
      mac: '52:54:00:00:00:01', timezone: 'UTC', locale: 'en_US.UTF-8',
      machineId: '00000000000000000000000000000000',
    },
    stale: false, outdated: false, exitChanged: false,
    privacy: { presets: [], blocked: [] },
    components: [], browserCap: 'ready', projects: 0,
    sshConfigEnabled: false, sshAlias: 'anclav-work', encrypted: false,
    hostBuildMode: 'off', personaEnabled: false, agentsEnabled: true,
    sizes: DRAWN.sizes, ports: [],
  } as unknown as ProfileDetail
}

const savedApi = {
  listProxies: api.listProxies,
  onProxyCheck: api.onProxyCheck,
  listServers: api.listServers,
  probeSshExitHostKey: api.probeSshExitHostKey,
  pickSshExitKeyFile: api.pickSshExitKeyFile,
  serverSshExitPrefill: api.serverSshExitPrefill,
  setExit: api.setExit,
  drawDevice: api.drawDevice,
  listTemplates: api.listTemplates,
  cpuModels: api.cpuModels,
  appSettings: api.appSettings,
  listProfiles: api.listProfiles,
  listFolders: api.listFolders,
  createProfile: api.createProfile,
  setBrowserInstalled: api.setBrowserInstalled,
  startMachine: api.startMachine,
  checkStartResources: api.checkStartResources,
}

afterEach(() => { Object.assign(api, savedApi) })

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByRole('option', { name: optionName })
  await userPress(item)
}

describe('ssh-exit-form pure helpers', () => {
  it('gates validity behind explicit TOFU confirmation and invalidates on host/port change', () => {
    let f = emptySshExitForm()
    f = updateSshHost(f, '203.0.113.10')
    f = updateSshPort(f, '22')
    f = { ...f, user: 'ubuntu' }
    f = updateSshPrivateKey(f, SAMPLE_KEY)

    assert.equal(isSshHostKeyVerified(f), false)
    assert.equal(isSshExitFormValid(f), false)

    const probed = applyProbedHostKey(f, PROBED_A, EP_A)
    assert.equal(probed.alreadyMatched, false)
    f = probed.form
    assert.equal(isSshHostKeyVerified(f), false, 'probed key is not trusted until confirmed')
    assert.equal(isSshExitFormValid(f), false)

    f = trustProbedHostKey(f)
    assert.equal(isSshHostKeyVerified(f), true)
    assert.equal(isSshExitFormValid(f), true)

    // Re-probing the identical key keeps verification intact.
    const sameProbe = applyProbedHostKey(f, PROBED_A, EP_A)
    assert.equal(sameProbe.alreadyMatched, true)
    assert.equal(isSshHostKeyVerified(sameProbe.form), true)

    // Re-probing a different key requires fresh TOFU confirmation.
    const changedProbe = applyProbedHostKey(f, PROBED_B, EP_A)
    assert.equal(changedProbe.alreadyMatched, false)
    assert.equal(isSshHostKeyVerified(changedProbe.form), false)

    // Changing host or port invalidates any previous verification.
    const afterHostEdit = updateSshHost(f, '198.51.100.5')
    assert.equal(isSshHostKeyVerified(afterHostEdit), false)
    assert.equal(afterHostEdit.hostKey, '')

    const afterPortEdit = updateSshPort(f, '2222')
    assert.equal(isSshHostKeyVerified(afterPortEdit), false)
    assert.equal(afterPortEdit.hostKey, '')
  })

  it('preserves fromServerId on prefill and clears it on manual private key edit', () => {
    const prefilled = applyServerPrefill(emptySshExitForm(), {
      serverId: 'srv-jump-1',
      host: '203.0.113.10',
      port: 2222,
      user: 'ubuntu',
      hostKey: PROBED_A.hostKey,
      fingerprint: PROBED_A.fingerprint,
      keySourceLabel: '~/.ssh/id_ed25519',
    }, 'eu-jump')

    assert.equal(prefilled.fromServerId, 'srv-jump-1')
    assert.equal(isSshHostKeyVerified(prefilled), true)
    assert.equal(isSshExitFormValid(prefilled), true)

    const payload = buildSshExitInput(prefilled)
    assert.deepEqual(payload, {
      kind: 'ssh',
      host: '203.0.113.10',
      port: 2222,
      user: 'ubuntu',
      hostKey: PROBED_A.hostKey,
      names: 'proxy',
      fromServerId: 'srv-jump-1',
    })

    const manual = updateSshPrivateKey(prefilled, SAMPLE_KEY)
    assert.equal(manual.fromServerId, null)
    assert.equal(manual.fromServerName, null)
    assert.deepEqual(buildSshExitInput(manual), {
      kind: 'ssh',
      host: '203.0.113.10',
      port: 2222,
      user: 'ubuntu',
      hostKey: PROBED_A.hostKey,
      names: 'proxy',
      privateKey: SAMPLE_KEY,
    })
  })

  it('keeps saved key/passphrase when host/port/user are unchanged and supports clearPassphrase', () => {
    const savedExit: ExitView = {
      kind: 'ssh',
      hasPassword: false,
      ssh: {
        host: '203.0.113.10',
        port: 22,
        user: 'ubuntu',
        hostKey: PROBED_A.hostKey,
        fingerprint: PROBED_A.fingerprint,
        names: 'proxy',
        hasPassphrase: true,
      },
    }
    const f = sshExitFormOf(savedExit)
    assert.equal(keepsSavedSshKey(f, savedExit), true)
    assert.equal(keepsSavedSshPassphrase(f, savedExit), true)
    assert.equal(isSshExitFormValid(f, savedExit), true)
    assert.equal(isSshExitFormDirty(f, savedExit), false)

    const cleared = { ...f, clearPassphrase: true }
    assert.equal(keepsSavedSshPassphrase(cleared, savedExit), false)
    assert.equal(isSshExitFormDirty(cleared, savedExit), true)
    assert.deepEqual(buildSshExitInput(cleared, savedExit), {
      kind: 'ssh',
      host: '203.0.113.10',
      port: 22,
      user: 'ubuntu',
      hostKey: PROBED_A.hostKey,
      names: 'proxy',
      clearPassphrase: true,
    })
  })
})

describe('ExitSection SSH Proxy UI & local proxy hint', () => {
  it('shows local 127.0.0.1 hint on SOCKS5 proxy exit', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    renderUi(h(ExitSection, {
      profile: sampleProfile({ kind: 'socks5', endpoint: '127.0.0.1:1080', hasPassword: false, names: 'proxy' }),
      onChange: () => {},
    }))
    assert.ok(screen.getByText(/127\.0\.0\.1/))
  })

  it('enforces TOFU host key confirmation and supports saved-server prefill in ExitSection', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.listServers = async () => [SAMPLE_SERVER]
    api.probeSshExitHostKey = async () => PROBED_A
    api.serverSshExitPrefill = async () => ({
      serverId: SAMPLE_SERVER.id,
      host: SAMPLE_SERVER.host,
      port: SAMPLE_SERVER.port,
      user: SAMPLE_SERVER.user,
      hostKey: PROBED_A.hostKey,
      fingerprint: PROBED_A.fingerprint,
      keySourceLabel: '~/.ssh/id_ed25519',
    })
    const sent: ExitInput[] = []
    api.setExit = async (_id, exit) => {
      sent.push(exit)
      return sampleProfile({
        kind: 'ssh',
        hasPassword: false,
        ssh: {
          host: exit.host ?? '',
          port: exit.port ?? 22,
          user: exit.user ?? '',
          hostKey: exit.hostKey ?? '',
          fingerprint: PROBED_A.fingerprint,
          names: exit.names ?? 'proxy',
          hasPassphrase: Boolean(exit.passphrase),
        },
      })
    }

    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')

    const saveBtn = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement
    assert.equal(saveBtn.disabled, true)

    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ubuntu' } })
    fireEvent.change(screen.getByLabelText('Private key'), { target: { value: SAMPLE_KEY } })
    assert.equal(saveBtn.disabled, true, 'Save stays disabled before verifying host key')

    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    assert.ok(await screen.findByText(PROBED_A.fingerprint))
    assert.equal(saveBtn.disabled, true, 'Save stays disabled until user clicks Trust')

    await userClick(screen.getByRole('button', { name: 'Trust this host key' }))
    assert.equal(saveBtn.disabled, false)

    // Changing host invalidates trust immediately.
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '198.51.100.9' } })
    assert.equal(saveBtn.disabled, true)

    // Fill from saved server restores pinned key and sets fromServerId without pasting private key.
    await pickOption('Fill from saved server', 'eu-jump ubuntu@203.0.113.10:2222')
    assert.ok(await screen.findByText('Using key from eu-jump (~/.ssh/id_ed25519)'))
    assert.equal(saveBtn.disabled, false)

    await userClick(saveBtn)
    await waitFor(() => assert.equal(sent.length, 1))
    assert.equal(sent[0].kind, 'ssh')
    assert.equal(sent[0].fromServerId, 'srv-jump-1')
    assert.equal(sent[0].hostKey, PROBED_A.hostKey)
  })
})

describe('NewProfileDialog SSH Proxy flow', () => {
  it('gates Create & Start until SSH fields and TOFU host key are verified, then calls setExit', async () => {
    api.drawDevice = async () => DRAWN
    api.listServers = async () => []
    api.listProxies = async () => []
    api.listTemplates = async () => []
    api.cpuModels = async () => []
    api.appSettings = async () => APP_SETTINGS
    api.listProfiles = async () => []
    api.listFolders = async () => []
    api.setBrowserInstalled = async () => ({} as Awaited<ReturnType<typeof api.setBrowserInstalled>>)
    api.startMachine = async () => {}
    api.checkStartResources = async () => ({ ok: true, warnings: [] })
    api.probeSshExitHostKey = async () => PROBED_A
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-ssh', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    const savedExits: [string, ExitInput][] = []
    api.setExit = async (id, exit) => {
      savedExits.push([id, exit])
      return sampleProfile({ kind: 'ssh', hasPassword: false })
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'SSH Proxy')
    const createBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, true)

    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ubuntu' } })
    fireEvent.change(screen.getByLabelText('Private key'), { target: { value: SAMPLE_KEY } })
    assert.equal(createBtn.disabled, true)

    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    assert.ok(await screen.findByText(PROBED_A.fingerprint))
    assert.equal(createBtn.disabled, true)

    await userClick(screen.getByRole('button', { name: 'Trust this host key' }))
    assert.equal(createBtn.disabled, false)

    await userClick(createBtn)
    await waitFor(() => assert.equal(createdId, 'p-ssh'))
    assert.equal(savedExits.length, 1)
    assert.equal(savedExits[0][0], 'p-ssh')
    assert.equal(savedExits[0][1].kind, 'ssh')
    assert.equal(savedExits[0][1].host, '203.0.113.10')
    assert.equal(savedExits[0][1].hostKey, PROBED_A.hostKey)
  })
})
