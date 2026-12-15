/* Dual-mode CLI vs Desktop (GUI) flow for Claude Code, Codex, and OpenCode:
   POSIX command builders, top-bar dropdown visibility, segmented toggle defaults,
   1-click built-in terminal launch (local + Direct VPS + stopped VM start),
   harness-install hint, and Desktop not-installed state. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import {
  api, type ExternalAppView, type HarnessRow, type HarnessesView, type ProfileDetail,
} from '../src/shared/api.ts'
import {
  buildCliTerminalCommand, buildSshCliCommand, clearLastEditor, resetExternalAppsCacheForTests,
} from '../src/shared/external-apps-store.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { onShowTerminalTab } from '../src/features/terminal/index.ts'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work', name: 'Work', state: 'running', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'notInstalled', sshAlias: 'anclav-work', sshConfigEnabled: true,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    exitPin: { mode: 'off' }, components: [], stale: false, exitChanged: false, outdated: false,
    device: {
      hostname: 'debian-1a2b', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC',
      locale: 'en_US.UTF-8', mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
    ...overrides,
  }
}

function harnessRow(id: string, title: string, installed: string | null): HarnessRow {
  return {
    id, title, version: '1.0.0', installed, outdated: false, providers: [], signsIn: true,
    login: `${id} login`, headlessLogin: null, tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
  }
}

function harnessesView(rows: HarnessRow[]): HarnessesView {
  return { harnesses: rows, providers: [], endpoints: [], claudeCode: null, variables: [] }
}

describe('CLI command builders', () => {
  it('builds safe built-in terminal and external SSH commands across clean and metacharacter paths', () => {
    assert.equal(buildCliTerminalCommand('claude', '/home/dev/work/api'), 'cd /home/dev/work/api && claude')
    assert.equal(buildCliTerminalCommand('claude', '~'), 'cd ~ && claude')
    assert.equal(buildCliTerminalCommand('codex', ''), 'cd ~ && codex')
    assert.equal(buildCliTerminalCommand('opencode', '\x00\n\r\t\x1b\x7f'), 'cd ~ && opencode')
    assert.equal(buildCliTerminalCommand('claude', '/home/dev/my app'), "cd '/home/dev/my app' && claude")
    assert.equal(buildCliTerminalCommand('claude', "/home/dev/o'reilly"), "cd '/home/dev/o'\\''reilly' && claude")
    assert.equal(buildCliTerminalCommand('claude', '/home/dev/$HOME'), "cd '/home/dev/$HOME' && claude")
    assert.equal(buildCliTerminalCommand('claude', '/home/dev/app\nrm -rf /'), "cd '/home/dev/apprm -rf /' && claude")

    assert.equal(buildSshCliCommand('anclav-work', '/home/dev/work/api', 'claude'), 'ssh -t anclav-work "cd /home/dev/work/api && claude"')
    assert.equal(buildSshCliCommand('anclav-work', '~', 'codex'), 'ssh -t anclav-work "cd ~ && codex"')
    assert.equal(buildSshCliCommand('anclav-work', '\n\x7f', 'opencode'), 'ssh -t anclav-work "cd ~ && opencode"')

    const spaced = buildSshCliCommand('anclav-work', '/home/dev/my app', 'claude')
    assert.equal(spaced, "ssh -t anclav-work 'cd '\\''/home/dev/my app'\\'' && claude'")

    const dollar = buildSshCliCommand('anclav-work', '/home/dev/$HOME/`id`/"q"\\x', 'claude')
    assert.ok(dollar.startsWith("ssh -t anclav-work '"), 'metacharacter path must use outer single quotes')
    assert.ok(dollar.includes('$HOME'), 'preserves literal $HOME inside single quotes')

    const quoted = buildSshCliCommand('anclav-work', "/home/dev/o'reilly", 'claude')
    assert.equal(quoted, "ssh -t anclav-work 'cd '\\''/home/dev/o'\\''\\'\\'''\\''reilly'\\'' && claude'")

    assert.equal(buildCliTerminalCommand('claude', '-foo'), 'cd -- -foo && claude')
    assert.equal(buildCliTerminalCommand('claude', '/home/dev\u009b31m'), 'cd /home/dev31m && claude')
    assert.equal(
      buildSshCliCommand('-oProxyCommand=id', '/home/dev', 'claude'),
      'ssh -t -- \'-oProxyCommand=id\' "cd /home/dev && claude"',
    )
    assert.equal(
      buildSshCliCommand('anclav-work', '-L', 'codex'),
      "ssh -t anclav-work 'cd -- '\\''-L'\\'' && codex'",
    )
  })
})

describe('Top-bar dropdown for dual-mode agents', () => {
  it('lists Claude Code, Codex, and OpenCode even when Desktop GUI is not installed and opens directly to CLI', async () => {
    const origListApps = api.listExternalApps
    const origGetProfile = api.getProfile
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origExitAddress = api.exitAddress
    resetExternalAppsCacheForTests()
    clearLastEditor()

    const apps: ExternalAppView[] = [
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: false, directRemote: false },
      { id: 'codex', title: 'Codex', kind: 'manager', installed: false, directRemote: false },
      { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
      { id: 'orca', title: 'Orca', kind: 'manager', installed: false, directRemote: false },
    ]
    const profile = sampleProfile()
    api.listExternalApps = async () => apps
    api.getProfile = async () => profile
    api.listProjects = async () => []
    api.harnesses = async () => harnessesView([harnessRow('claude-code', 'Claude Code', '2.1.0')])
    api.exitAddress = async () => ({ ip: '1.2.3.4', country: 'US' })

    try {
      renderUi(h(ProfileTopBar, { profileId: profile.id, profile }))
      await screen.findByRole('button', { name: 'Open in Cursor' })
      await userClick(screen.getByRole('button', { name: 'Choose editor' }))

      const claudeItem = await screen.findByRole('menuitem', { name: 'Claude Code' })
      const codexItem = screen.getByRole('menuitem', { name: 'Codex' })
      const openCodeItem = screen.getByRole('menuitem', { name: 'OpenCode' })
      assert.ok(claudeItem.textContent?.includes('CLI · SSH'))
      assert.ok(codexItem.textContent?.includes('CLI · SSH'))
      assert.ok(openCodeItem.textContent?.includes('CLI · SSH'))
      assert.equal(screen.queryByRole('menuitem', { name: 'Orca' }), null)

      await userClick(claudeItem)
      const backBtn = await screen.findByRole('button', { name: 'Back to apps' })
      assert.ok(backBtn.textContent?.includes('Claude Code'))
      assert.ok(screen.getByRole('button', { name: 'Launch in Terminal' }))
    } finally {
      api.listExternalApps = origListApps
      api.getProfile = origGetProfile
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.exitAddress = origExitAddress
      resetExternalAppsCacheForTests()
      clearLastEditor()
    }
  })
})

describe('ConnectEditorDialog CLI vs Desktop tabs', () => {
  it('defaults to CLI when Desktop GUI is absent, switches both ways, and shows Desktop not-installed state', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses

    const apps: ExternalAppView[] = [
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: false, directRemote: false },
      { id: 'codex', title: 'Codex', kind: 'manager', installed: true, directRemote: false },
    ]
    api.listExternalApps = async () => apps
    api.listProjects = async () => []
    api.harnesses = async () => harnessesView([
      harnessRow('claude-code', 'Claude Code', '2.1.0'),
      harnessRow('codex', 'Codex CLI', '0.174.0'),
    ])

    try {
      renderUi(h(ConnectEditorDialog, { profile: sampleProfile(), open: true, onClose: () => {} }))

      await waitFor(() => assert.ok(screen.getByText('CLI in machine · runs in Terminal or SSH')))
      assert.ok(screen.getByText('CLI in machine · Desktop app over SSH'))

      // Claude Desktop not installed → opens on CLI tab by default.
      await userClick(screen.getByRole('button', { name: /Claude Code/ }))
      assert.ok(await screen.findByRole('button', { name: 'Launch in Terminal' }))
      assert.equal(screen.queryByRole('button', { name: 'Open Claude Desktop' }), null)

      // Switch to Desktop tab: shows disabled Open Claude Desktop + calm note.
      await userClick(screen.getByRole('button', { name: 'Desktop' }))
      const openClaude = await screen.findByRole('button', { name: 'Open Claude Desktop' }) as HTMLButtonElement
      assert.equal(openClaude.textContent?.trim(), 'Open Claude Desktop')
      assert.equal(openClaude.disabled, true)
      assert.ok(screen.getByText('Claude Desktop is not installed on this computer.'))

      // Switch back to CLI tab in 1 click.
      await userClick(screen.getByRole('button', { name: 'CLI' }))
      assert.ok(await screen.findByRole('button', { name: 'Launch in Terminal' }))

      // Go back and pick Codex (installed: true) → opens on Desktop tab by default.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      await userClick(await screen.findByRole('button', { name: /Codex/ }))
      const openCodex = await screen.findByRole('button', { name: 'Open Codex' }) as HTMLButtonElement
      assert.equal(openCodex.disabled, false)
      assert.equal(screen.queryByText('Codex is not installed on this computer.'), null)
      assert.equal(screen.queryByRole('button', { name: 'Launch in Terminal' }), null)

      // Switch Codex to CLI tab in 1 click.
      await userClick(screen.getByRole('button', { name: 'CLI' }))
      assert.ok(await screen.findByRole('button', { name: 'Launch in Terminal' }))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
    }
  })

  it('launches CLI in built-in terminal on Direct VPS home path, copies SSH command, and starts stopped VM', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origFilesHome = api.filesHome
    const origTerminalType = api.terminalType
    const origStartMachine = api.startMachine
    const origWrite = clipboard.write

    const typed: [string, string][] = []
    const shown: string[] = []
    const copied: string[] = []
    const started: string[] = []
    let closed = 0

    const apps: ExternalAppView[] = [
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: false, directRemote: false },
    ]
    api.listExternalApps = async () => apps
    api.listProjects = async () => []
    api.harnesses = async () => harnessesView([harnessRow('claude-code', 'Claude Code', '2.1.0')])
    api.filesHome = async () => '/home/ubuntu'
    api.terminalType = async (id, text) => { typed.push([id, text]) }
    api.startMachine = async id => { started.push(id) }
    clipboard.write = async text => { copied.push(text) }
    const unsub = onShowTerminalTab(id => { shown.push(id) })

    try {
      const directProfile = sampleProfile({
        id: 'vps-1', name: 'VPS', sshAlias: 'anclav-vps-1', state: 'running',
        location: 'server', runtimeMode: 'direct_host',
      })
      const view = renderUi(h(ConnectEditorDialog, {
        profile: directProfile, open: true, initialAppId: 'claude', onClose: () => { closed += 1 },
      }))

      const expectedSsh = `ssh -t anclav-vps-1 "sh -lc 'cd /home/ubuntu && claude'"`
      await waitFor(() => assert.ok(screen.getByText(expectedSsh)))
      await userClick(screen.getByRole('button', { name: `Copy ${expectedSsh}` }))
      await waitFor(() => assert.deepEqual(copied, [expectedSsh]))

      await userClick(screen.getByRole('button', { name: 'Launch in Terminal' }))
      await waitFor(() => assert.deepEqual(typed, [['vps-1', 'cd /home/ubuntu && claude\r']]))
      assert.deepEqual(shown, ['vps-1'])
      assert.equal(closed, 1)
      assert.deepEqual(started, [])

      // Stopped local profile starts the VM before running in terminal.
      const stoppedProfile = sampleProfile({ id: 'local-1', state: 'stopped' })
      view.rerender(h(ConnectEditorDialog, {
        profile: stoppedProfile, open: true, initialAppId: 'claude', onClose: () => { closed += 1 },
      }))
      await userClick(await screen.findByRole('button', { name: 'Launch in Terminal' }))
      await waitFor(() => assert.deepEqual(started, ['local-1']))
      await waitFor(() => assert.deepEqual(typed.at(-1), ['local-1', 'cd /home/dev && claude\r']))
      assert.equal(shown.at(-1), 'local-1')
      assert.equal(closed, 2)
    } finally {
      unsub()
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.filesHome = origFilesHome
      api.terminalType = origTerminalType
      api.startMachine = origStartMachine
      clipboard.write = origWrite
    }
  })

  it('shows not-installed CLI hint with Configure → AI Agents only when harness installed is null', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    let closed = 0
    let openedProviders = 0

    const apps: ExternalAppView[] = [
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: false, directRemote: false },
      { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
    ]
    api.listExternalApps = async () => apps
    api.listProjects = async () => []
    api.harnesses = async () => harnessesView([
      harnessRow('claude-code', 'Claude Code', '2.1.0'),
      harnessRow('opencode', 'OpenCode', null),
    ])

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile(), open: true,
        onClose: () => { closed += 1 },
        onOpenProviders: () => { openedProviders += 1 },
      }))

      // Installed CLI (Claude Code): hint must NOT render.
      await userClick(await screen.findByRole('button', { name: /Claude Code/ }))
      await screen.findByRole('button', { name: 'Launch in Terminal' })
      assert.equal(screen.queryByText('Claude Code CLI is not installed in this profile yet.'), null)
      assert.equal(screen.queryByRole('button', { name: 'Configure → AI Agents' }), null)

      // Not-installed CLI (OpenCode): calm hint + Configure → AI Agents button renders and navigates.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      await userClick(await screen.findByRole('button', { name: /OpenCode/ }))
      assert.ok(await screen.findByText('OpenCode CLI is not installed in this profile yet.'))
      await userClick(screen.getByRole('button', { name: 'Configure → AI Agents' }))
      assert.equal(closed, 1)
      assert.equal(openedProviders, 1)
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
    }
  })

  it('guards starting state, agentsEnabled=false, and auto-enables SSH config on External terminal copy', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origTerminalType = api.terminalType
    const origStartMachine = api.startMachine
    const origSetSshConfig = api.setSshConfig
    const origWrite = clipboard.write
    const started: string[] = []
    const typed: [string, string][] = []
    const sshEnabledCalls: boolean[] = []
    let harnessCalls = 0

    api.listExternalApps = async () => [
      { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
    ]
    api.listProjects = async () => []
    api.harnesses = async () => { harnessCalls += 1; return harnessesView([harnessRow('opencode', 'OpenCode', null)]) }
    api.terminalType = async (id, text) => { typed.push([id, text]) }
    api.startMachine = async id => { started.push(id) }
    api.setSshConfig = async on => { sshEnabledCalls.push(on); return {} as Awaited<ReturnType<typeof api.setSshConfig>> }
    clipboard.write = async () => {}

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({
          id: 'clean-1', sshAlias: 'anclav-clean-1', state: 'starting', agentsEnabled: false, sshConfigEnabled: false,
        }),
        open: true,
        initialAppId: 'opencode',
        onClose: () => {},
        onOpenProviders: () => {},
      }))

      await screen.findByRole('button', { name: 'Launch in Terminal' })
      // Clean Linux (agentsEnabled=false): no harnesses fetch, no hint, no broken Configure → AI Agents link.
      assert.equal(harnessCalls, 0)
      assert.equal(screen.queryByText('OpenCode CLI is not installed in this profile yet.'), null)
      assert.equal(screen.queryByRole('button', { name: 'Configure → AI Agents' }), null)

      // Copying External terminal command auto-enables ~/.ssh/config when sshConfigEnabled is false.
      await userClick(screen.getByRole('button', { name: /Copy ssh -t anclav-clean-1/ }))
      await waitFor(() => assert.deepEqual(sshEnabledCalls, [true]))

      // Starting profile goes straight to runInTerminal without calling startMachine (avoids Code::Busy).
      await userClick(screen.getByRole('button', { name: 'Launch in Terminal' }))
      await waitFor(() => assert.deepEqual(typed, [['clean-1', 'cd /home/dev && opencode\r']]))
      assert.deepEqual(started, [])
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.terminalType = origTerminalType
      api.startMachine = origStartMachine
      api.setSshConfig = origSetSshConfig
      clipboard.write = origWrite
    }
  })
})
