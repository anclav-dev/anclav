/* OverviewSection Connect row: only «Connect…» sits on the row; host and SSH
   command copy actions live inside ConnectEditorDialog. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ExternalAppView, type ProfileDetail } from '../src/shared/api.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    exitPin: { mode: 'off' },
    components: [],
    stale: false,
    exitChanged: false,
    outdated: false,
    device: {
      hostname: 'debian-1a2b',
      user: 'dev',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 8192,
      minDiskMib: 8192,
      comfortableDiskMib: 65536,
      maxDiskMib: 131072,
    },
    ...overrides,
  }
}

describe('OverviewSection Connect row', () => {
  it('keeps only Connect… on the row and exposes Copy host / Copy SSH command inside the dialog', async () => {
    const origSshCommand = api.sshCommand
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origWrite = clipboard.write
    const sshCalls: string[] = []
    const copied: string[] = []
    api.sshCommand = id => {
      sshCalls.push(id)
      return Promise.resolve('TERM=xterm-256color ssh -F /dev/null -o StrictHostKeyChecking=no dev@127.0.0.1 -p 2222')
    }
    api.listExternalApps = () => Promise.resolve<ExternalAppView[]>([
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
    ])
    api.listProjects = () => Promise.resolve([])
    clipboard.write = text => { copied.push(text); return Promise.resolve() }
    try {
      renderUi(h(OverviewSection, { profile: sampleProfile({ sshConfigEnabled: false }) }))
      assert.ok(screen.getByText('anclav-work'))
      assert.ok(screen.getByText('For Cursor, Zed, OpenCode, Claude Desktop (+11 more)'))
      assert.equal(screen.queryByRole('button', { name: 'Copy host' }), null)
      assert.equal(screen.queryByRole('button', { name: 'Copy the ssh command' }), null)
      assert.equal(screen.queryByRole('button', { name: 'Copy SSH command' }), null)

      await userClick(screen.getByRole('button', { name: 'Connect…' }))
      await waitFor(() => assert.ok(screen.getByText('Connect external app')))
      assert.ok(screen.getByText('SSH hosts will be enabled automatically when you connect.'))

      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Copy host' })))
      await userClick(screen.getByRole('button', { name: 'Copy host' }))
      await waitFor(() => assert.deepEqual(copied, ['anclav-work']))

      await userClick(screen.getByRole('button', { name: 'Copy SSH command' }))
      await waitFor(() => assert.deepEqual(sshCalls, ['work']))
      assert.equal(copied[1], 'TERM=xterm-256color ssh -F /dev/null -o StrictHostKeyChecking=no dev@127.0.0.1 -p 2222')
    } finally {
      api.sshCommand = origSshCommand
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      clipboard.write = origWrite
    }
  })

  it('copies clean ssh anclav-<id> command inside dialog when sshConfigEnabled is true', async () => {
    const origWrite = clipboard.write
    const origSshCommand = api.sshCommand
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const copied: string[] = []
    let verboseCalled = false
    clipboard.write = text => { copied.push(text); return Promise.resolve() }
    api.sshCommand = () => { verboseCalled = true; return Promise.resolve('should-not-be-used') }
    api.listExternalApps = () => Promise.resolve<ExternalAppView[]>([
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
    ])
    api.listProjects = () => Promise.resolve([])
    try {
      renderUi(h(OverviewSection, { profile: sampleProfile({ sshConfigEnabled: true }) }))
      await userClick(screen.getByRole('button', { name: 'Connect…' }))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Copy SSH command' })))
      await userClick(screen.getByRole('button', { name: 'Copy SSH command' }))
      await waitFor(() => assert.deepEqual(copied, ['ssh anclav-work']))
      assert.equal(verboseCalled, false)
    } finally {
      clipboard.write = origWrite
      api.sshCommand = origSshCommand
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
    }
  })

  it('shows Connect row when agents are off but profile has synced projects', () => {
    renderUi(h(OverviewSection, {
      profile: sampleProfile({ agentsEnabled: false, projects: 1 }),
    }))
    assert.ok(screen.getByRole('button', { name: 'Connect…' }))
  })
})
