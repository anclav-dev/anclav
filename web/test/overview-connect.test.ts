/* OverviewSection Connect row: only «Connect…» sits on the row; host and SSH
   command copy actions live inside ConnectEditorDialog. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ConnectExternalResult, type ExternalAppView, type ProfileDetail } from '../src/shared/api.ts'
import {
  clearLastEditor, pickPrimaryEditor, resetExternalAppsCacheForTests,
} from '../src/shared/external-apps-store.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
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

describe('Top-bar editor dropdown, initialAppId, Antigravity 2.0 & launch toasts', () => {
  it('ignores lastUsedId in pickPrimaryEditor when that app is no longer directRemote', () => {
    const apps: ExternalAppView[] = [
      { id: 'antigravity', title: 'Antigravity', kind: 'manager', installed: true, directRemote: false },
      { id: 'vscodium', title: 'VSCodium', kind: 'editor', installed: true, directRemote: true },
    ]
    assert.equal(pickPrimaryEditor(apps, 'antigravity')?.id, 'vscodium')
    const managersOnly: ExternalAppView[] = [
      { id: 'antigravity', title: 'Antigravity', kind: 'manager', installed: true, directRemote: false },
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: true, directRemote: false },
    ]
    assert.equal(pickPrimaryEditor(managersOnly, 'antigravity'), null)
  })

  it('groups top-bar dropdown and opens Claude Desktop directly into its guided setup screen', async () => {
    const origListApps = api.listExternalApps
    const origGetProfile = api.getProfile
    const origListProjects = api.listProjects
    const origExitAddress = api.exitAddress
    resetExternalAppsCacheForTests()
    clearLastEditor()

    const apps: ExternalAppView[] = [
      { id: 'vscodium', title: 'VSCodium', kind: 'editor', installed: true, directRemote: true },
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: true, directRemote: false },
      { id: 'orca', title: 'Orca', kind: 'manager', installed: true, directRemote: false },
    ]
    const runningProfile = sampleProfile({ state: 'running', sshConfigEnabled: true })
    let resolveDialogApps: ((list: ExternalAppView[]) => void) | null = null
    let listCalls = 0
    api.listExternalApps = () => {
      listCalls += 1
      if (listCalls === 1) return Promise.resolve(apps)
      return new Promise<ExternalAppView[]>(resolve => { resolveDialogApps = resolve })
    }
    api.getProfile = async () => runningProfile
    api.listProjects = async () => []
    api.exitAddress = async () => ({ ip: '1.2.3.4', country: 'US' })

    try {
      renderUi(h(ProfileTopBar, { profileId: runningProfile.id, profile: runningProfile }))
      assert.ok(await screen.findByRole('button', { name: 'Open in VSCodium' }))

      await userClick(screen.getByRole('button', { name: 'Choose editor' }))
      assert.ok(await screen.findByText('Direct SSH'))
      assert.ok(screen.getByText('Connect via SSH'))
      assert.ok(screen.getByRole('menuitem', { name: /Open in Cursor/ }))
      const claudeItem = screen.getByRole('menuitem', { name: 'Claude Desktop' })
      assert.ok(claudeItem.textContent?.includes('Guide'))

      await userClick(claudeItem)
      assert.ok(await screen.findByText('Connect external app'))
      // While dialog apps are loading, show skeleton and never flash the generic apps list.
      assert.equal(screen.queryByText('Apps on this computer'), null)
      await waitFor(() => assert.ok(resolveDialogApps !== null))
      await act(async () => { resolveDialogApps!(apps) })

      // Lands immediately on Claude Desktop's guided setup box without a second click.
      const backBtn = await screen.findByRole('button', { name: 'Back to apps' })
      assert.ok(backBtn.textContent?.includes('Claude Desktop'))
      assert.ok(screen.getByRole('button', { name: 'Open Claude Desktop' }))
      assert.equal(screen.queryByText('Apps on this computer'), null)

      // Clicking back returns to the full apps list with Copy host / Copy SSH command visible.
      await userClick(backBtn)
      assert.ok(await screen.findByText('Apps on this computer'))
      assert.ok(screen.getByRole('button', { name: 'Copy host' }))
      assert.ok(screen.getByRole('button', { name: 'Copy SSH command' }))
    } finally {
      api.listExternalApps = origListApps
      api.getProfile = origGetProfile
      api.listProjects = origListProjects
      api.exitAddress = origExitAddress
      resetExternalAppsCacheForTests()
      clearLastEditor()
    }
  })

  it('renders Antigravity 2.0 role description and 3-step MCP/SSH guide cleanly', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const agy2: ExternalAppView[] = [
      { id: 'antigravity', title: 'Antigravity', kind: 'manager', installed: true, directRemote: false },
    ]
    api.listExternalApps = async () => agy2
    api.listProjects = async () => []

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ sshConfigEnabled: true }), open: true, onClose: () => {},
      }))
      assert.ok(await screen.findByText('AI app · connect via MCP or SSH'))
      await userClick(screen.getByRole('button', { name: /Antigravity/ }))
      assert.ok(await screen.findByRole('button', { name: 'Open Antigravity' }))
      assert.equal(document.querySelectorAll('ol li').length, 3)
      assert.ok(screen.getByText('ssh anclav-work'))
      assert.ok(screen.getByText(/Settings → MCP in anclav/))
      assert.ok(screen.getByText('Inside the machine, open /home/dev and run agy, claude, opencode, or codex.'))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
    }
  })

  it('shows next-step terminal guidance toast when launching VSCodium and AI IDE toast for Cursor', async () => {
    const origListApps = api.listExternalApps
    const origConnect = api.connectExternalApp
    const origExitAddress = api.exitAddress
    resetExternalAppsCacheForTests()
    clearLastEditor()

    const apps: ExternalAppView[] = [
      { id: 'vscodium', title: 'VSCodium', kind: 'editor', installed: true, directRemote: true },
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
    ]
    const runningProfile = sampleProfile({ state: 'running', sshConfigEnabled: true })
    api.listExternalApps = async () => apps
    api.exitAddress = async () => ({ ip: '1.2.3.4', country: 'US' })
    api.connectExternalApp = async () => ({
      sshAlias: 'anclav-work', guestPath: '/home/dev', sshEnabled: true, launched: true, directRemote: true,
    } as ConnectExternalResult)

    try {
      renderUi(h(ProfileTopBar, { profileId: runningProfile.id, profile: runningProfile }))
      await userClick(await screen.findByRole('button', { name: 'Open in VSCodium' }))
      assert.ok(await screen.findByText('Opened in VSCodium — open its terminal (Ctrl+`) and run claude, opencode, or codex'))
      await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Choose editor' }) as HTMLButtonElement).disabled, false))

      await userClick(screen.getByRole('button', { name: 'Choose editor' }))
      await userClick(await screen.findByRole('menuitem', { name: /Open in Cursor/ }))
      assert.ok(await screen.findByText('Opened in Cursor — use its agent chat or terminal (Ctrl+`) inside this machine'))
      await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Choose editor' }) as HTMLButtonElement).disabled, false))
    } finally {
      api.listExternalApps = origListApps
      api.connectExternalApp = origConnect
      api.exitAddress = origExitAddress
      resetExternalAppsCacheForTests()
      clearLastEditor()
    }
  })
})
