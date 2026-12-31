/* SSH jump host & P1 regression tests (split from `ssh-exit.test.ts`):
   - Saved jump credentials & target invalidation (`ssh-exit-form.ts`)
   - Two-hop bastion -> target probing and remote supplied-key confirmation
   - Soft-lock guard (`applyServerPrefill` clears `jump`/`suppliedKey`, jump toggle clears `routed`)
   - `SshJumpFields` retry error clear, `matchNote` on unchanged `Re-verify`, profile switch reset
   - `NewProfileDialog` host-key trust invalidation on Location / Server switch. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import {
  api, CoreError, type AppSettings, type DrawnDevice, type ExitInput, type ExitView,
  type ProbedSshHostKeyView, type ProfileDetail, type ServerView,
} from '../src/shared/api.ts'
import { previewExitViewOf, previewSshExitApi } from '../src/shared/api-preview-servers.ts'
import {
  applyServerPrefill, buildSshExitInput, changeJump, changeTargetKey, clearSshHostKeyTrust,
  emptySshExitForm, isSshExitFormDirty, isSshExitFormValid, isSshHostKeyVerified, jumpForProbe,
  sshExitFormOf, updateSshHost, type SshExitFormState,
} from '../src/shared/ssh-exit-form.ts'
import { SshJumpFields } from '../src/shared/ssh-jump-fields.tsx'

const SAMPLE_KEY = '-----BEGIN OPENSSH PRIVATE KEY-----\nabc123\n-----END OPENSSH PRIVATE KEY-----'
const PROBED_A: ProbedSshHostKeyView = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostAKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostAFingerprint01',
}
const PROBED_B: ProbedSshHostKeyView = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostBKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostBFingerprint02',
}

function makeServer(id: string, name: string, host: string): ServerView {
  return {
    id, name, host, port: 2222, user: 'ubuntu', isRoot: false, profiles: [],
    defaultMode: 'micro_vm', supportsMicroVm: true, supportsDirectHost: false, hasDirectProfile: false,
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
    usable: true, installable: true, hostKey: 'ssh-ed25519 SHA256:HostAFingerprint01',
  }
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
  updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

function sampleProfile(exitView: ExitView = { kind: 'none', hasPassword: false }, id = 'work'): ProfileDetail {
  return {
    id, name: 'Work', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 },
    device: {
      hostname: 'dev', user: 'user', cpu: 'neoverse-n1', diskSerial: 'DISK1',
      mac: '52:54:00:00:00:01', timezone: 'UTC', locale: 'en_US.UTF-8',
      machineId: '00000000000000000000000000000000',
    },
    stale: false, outdated: false, exitChanged: false, privacy: { presets: [], blocked: [] },
    components: [], browserCap: 'ready', projects: 0, sshConfigEnabled: false, sshAlias: 'anclav-work',
    encrypted: false, hostBuildMode: 'off', personaEnabled: false, agentsEnabled: true,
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

describe('SSH jump host', () => {
  it('keeps saved keys out of IPC and invalidates target trust when the route changes', () => {
    const saved: ExitView = {
      kind: 'ssh', hasPassword: false,
      ssh: {
        host: 'target.internal', user: 'alice', port: 22, names: 'proxy', hasPassphrase: false, ...PROBED_B,
        jump: { host: 'bastion.example', user: 'bob', port: 2200, hasPassphrase: true, ...PROBED_A },
      },
    }
    const form = sshExitFormOf(saved)
    assert.ok(form.jump)
    assert.equal(isSshExitFormDirty(form, saved), false)
    const via = jumpForProbe(form, saved)
    assert.ok(via)
    assert.equal(via.privateKey, undefined)
    assert.equal(via.passphrase, undefined)
    assert.equal(via.hostKey, PROBED_A.hostKey)
    const changed = changeJump(form, updateSshHost(form.jump, 'other.example'))
    assert.equal(jumpForProbe(changed, saved), null)
    assert.equal(buildSshExitInput(changed, saved), null)
    assert.equal(isSshHostKeyVerified(changed), false)
    const removed = changeJump(form)
    assert.ok(isSshExitFormDirty(removed, saved))
    assert.equal(isSshHostKeyVerified(removed), false)

    // Preview helper strips `names` from `ssh.jump`.
    const preview = previewExitViewOf({
      kind: 'ssh', host: 'target.internal', port: 22, user: 'alice', hostKey: PROBED_B.hostKey, names: 'proxy',
      jump: { host: 'bastion.example', port: 2200, user: 'bob', hostKey: PROBED_A.hostKey },
    })
    assert.ok(preview.ssh?.jump)
    assert.equal('names' in preview.ssh.jump, false)
  })

  it('clears jump and suppliedKey on applyServerPrefill and clears routed state on jump toggle (no soft-lock)', async () => {
    const withJump = changeTargetKey(
      changeJump(emptySshExitForm(), { ...emptySshExitForm(), host: 'bastion.example', user: 'bob' }),
      PROBED_B.hostKey,
    )
    const prefilled = applyServerPrefill(withJump, {
      serverId: 'srv-1', host: '203.0.113.10', port: 2222, user: 'ubuntu',
      hostKey: PROBED_A.hostKey, fingerprint: PROBED_A.fingerprint,
    }, 'eu-jump')
    assert.equal(prefilled.jump, undefined)
    assert.equal(prefilled.suppliedKey, undefined)
    assert.equal(isSshExitFormValid(prefilled), true)
    assert.equal(buildSshExitInput(prefilled)?.fromServerId, 'srv-1')

    // In UI, toggling SSH jump host clears a stale routed-server probe error.
    api.listServers = async () => [makeServer('srv-1', 'eu-jump', '203.0.113.10')]
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.probeSshExitHostKey = async () => {
      throw new CoreError({ kind: 'invalid', code: 'sshExitRouted', params: { server: 'srv-1', name: 'eu-jump' } })
    }
    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    assert.ok(await screen.findByRole('button', { name: 'Use “eu-jump”' }))

    await userClick(screen.getByRole('switch', { name: 'SSH jump host' }))
    assert.equal(screen.queryByRole('button', { name: 'Use “eu-jump”' }), null)
  })

  it('only probes the target after trusting the bastion and sends both pins on save', async () => {
    api.listServers = async () => []
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    const probes: Array<[string, ExitInput['jump']]> = []
    api.probeSshExitHostKey = async (host, _port, from) => {
      probes.push([host, from?.jump])
      return from?.jump ? PROBED_B : PROBED_A
    }
    const sent: ExitInput[] = []
    api.setExit = async (_id, input) => { sent.push(input); return sampleProfile() }
    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')
    await userClick(screen.getByRole('switch', { name: 'SSH jump host' }))
    const fill = (name: string, a: string, b: string) => {
      const both = screen.getAllByLabelText(name)
      fireEvent.change(both[0], { target: { value: a } })
      fireEvent.change(both[1], { target: { value: b } })
    }
    fill('Host', 'bastion.example', 'target.internal')
    fill('User', 'jump', 'ops')
    fill('Private key', 'jump-key', 'target-key')
    const verify = screen.getAllByRole('button', { name: 'Verify host key' })
    assert.equal((verify[1] as HTMLButtonElement).disabled, true)
    await userClick(verify[0])
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    assert.deepEqual(probes.map(([host, via]) => [host, via?.hostKey]), [
      ['bastion.example', undefined], ['target.internal', PROBED_A.hostKey],
    ])
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.equal(sent.length, 1))
    assert.equal(sent[0].hostKey, PROBED_B.hostKey)
    assert.equal(sent[0].privateKey, 'target-key')
    assert.equal(sent[0].jump?.hostKey, PROBED_A.hostKey)
    assert.equal(sent[0].jump?.privateKey, 'jump-key')
  })

  it('remote jump exits confirm the supplied target key without probing the target directly', async () => {
    const profile = sampleProfile({
      kind: 'ssh', hasPassword: false,
      ssh: {
        host: 'target.internal', user: 'alice', port: 22, names: 'proxy', hasPassphrase: false, ...PROBED_A,
        jump: { host: 'bastion.example', user: 'bob', port: 2200, hasPassphrase: true, ...PROBED_A },
      },
    })
    profile.location = 'server'
    const supplied: Array<string | undefined> = []
    api.listServers = async () => []
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.probeSshExitHostKey = async (_host, _port, from) => {
      assert.equal(from?.profileId, profile.id)
      assert.equal(from?.jump?.host, 'bastion.example')
      supplied.push(from?.suppliedKey)
      return PROBED_B
    }
    renderUi(h(ExitSection, { profile, onChange: () => {} }))
    const field = screen.getByPlaceholderText('ssh-ed25519 …')
    assert.equal((screen.getAllByRole('button', { name: 'Re-verify' })[1] as HTMLButtonElement).disabled, true)
    fireEvent.change(field, { target: { value: PROBED_B.hostKey } })
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    assert.ok(await screen.findByText(PROBED_B.fingerprint))
    assert.deepEqual(supplied, [PROBED_B.hostKey])
    const save = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement
    assert.ok(save.disabled)
    await userClick(screen.getByRole('button', { name: 'Trust this host key' }))
    assert.equal(save.disabled, false)
    fireEvent.change(field, { target: { value: 'changed' } })
    assert.ok(save.disabled)
  })

  it('clears jump probe error on retry, shows matchNote on unchanged Re-verify, and resets on profile switch', async () => {
    let call = 0
    let resolveRetry!: (value: ProbedSshHostKeyView) => void
    api.probeSshExitHostKey = () => {
      call += 1
      if (call === 1) return Promise.reject(new Error('bastion timeout'))
      if (call === 2) return new Promise<ProbedSshHostKeyView>(resolve => { resolveRetry = resolve })
      if (call === 3) return Promise.resolve(PROBED_A)
      return Promise.reject(new Error('stale profile error'))
    }
    function Harness() {
      const [profileId, setProfileId] = useState('prof-a')
      const [form, setForm] = useState<SshExitFormState>(() => ({
        ...emptySshExitForm(),
        jump: { ...emptySshExitForm(), host: 'bastion.example', user: 'jump', privateKey: SAMPLE_KEY },
      }))
      return h('div', null,
        h('button', { type: 'button', onClick: () => setProfileId('prof-b') }, 'Switch profile'),
        h(SshJumpFields, { profileId, form, busy: false, onChange: setForm }),
      )
    }
    renderUi(h(Harness))

    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    assert.ok(await screen.findByText('bastion timeout'))

    // Retrying clears the old error before the new probe settles.
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Verify host key' })) })
    assert.equal(screen.queryByText('bastion timeout'), null)
    await act(async () => { resolveRetry(PROBED_A) })
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    assert.ok(screen.getByText('Host key verified'))

    // Re-verifying with identical key shows the matchNote.
    await userClick(screen.getByRole('button', { name: 'Re-verify' }))
    assert.ok(await screen.findByText('Host key matches pinned key'))

    // Switching profile resets both error and matchNote on the mounted component.
    await userClick(screen.getByRole('button', { name: 'Re-verify' }))
    assert.ok(await screen.findByText('stale profile error'))
    await userClick(screen.getByRole('button', { name: 'Switch profile' }))
    assert.equal(screen.queryByText('stale profile error'), null)
    assert.equal(screen.queryByText('Host key matches pinned key'), null)
  })

  it('invalidates host-key trust on Location and Server switches in NewProfileDialog', async () => {
    const saved: ExitView = {
      kind: 'ssh', hasPassword: false,
      ssh: {
        host: 'target.internal', user: 'alice', port: 22, names: 'proxy', hasPassphrase: false, ...PROBED_B,
        jump: { host: 'bastion.example', user: 'bob', port: 2200, hasPassphrase: false, ...PROBED_A },
      },
    }
    const cleared = clearSshHostKeyTrust({ ...sshExitFormOf(saved), suppliedKey: PROBED_B.hostKey })
    assert.equal(cleared.hostKey, '')
    assert.equal(cleared.trustedForHost, '')
    assert.equal(cleared.suppliedKey, undefined)
    assert.equal(cleared.jump?.hostKey, '')
    assert.equal(cleared.jump?.trustedForHost, '')

    const srv1 = makeServer('srv-1', 'srv-one', '198.51.100.1')
    const srv2 = makeServer('srv-2', 'srv-two', '198.51.100.2')
    api.drawDevice = async () => DRAWN
    api.listServers = async () => [srv1, srv2]
    api.listProxies = async () => []
    api.listTemplates = async () => []
    api.cpuModels = async () => []
    api.appSettings = async () => APP_SETTINGS
    api.listProfiles = async () => []
    api.listFolders = async () => []
    const probedFrom: Array<string | undefined> = []
    api.probeSshExitHostKey = async (_h, _p, from) => { probedFrom.push(from?.serverId); return PROBED_A }

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'SSH Proxy')
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ubuntu' } })
    fireEvent.change(screen.getByLabelText('Private key'), { target: { value: SAMPLE_KEY } })
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    const createBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, false)

    // Switching Location from This computer -> Server must invalidate local trust.
    await pickOption('Location', 'Server')
    assert.equal(createBtn.disabled, true)
    assert.equal(screen.queryByText('Host key verified'), null)

    // Re-verifying probes from srv-1, then switching Server -> srv-two invalidates again.
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    assert.equal(createBtn.disabled, false)
    assert.deepEqual(probedFrom, [undefined, 'srv-1'])

    await pickOption('Server', 'srv-two')
    assert.equal(createBtn.disabled, true)
    assert.equal(screen.queryByText('Host key verified'), null)
  })

  it('previewSshExitApi.probeSshExitHostKey honors suppliedKey and rejects malformed keys', async () => {
    const preview = previewSshExitApi(v => Promise.resolve(v))
    const parsed = await preview.probeSshExitHostKey('target.internal', 22, {
      suppliedKey: '  ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQTest comment@host  ',
    })
    assert.equal(parsed.keyType, 'ssh-rsa')
    assert.equal(parsed.hostKey, 'ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQTest')
    await assert.rejects(
      () => preview.probeSshExitHostKey('target.internal', 22, { suppliedKey: 'badkey' }),
      err => err instanceof CoreError && err.code === 'sshExit' && err.params.why === 'hostKey',
    )
  })
})
