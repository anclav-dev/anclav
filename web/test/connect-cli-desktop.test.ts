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

describe('Top-bar Connect app CTA for dual-mode agents', () => {
  it('opens ConnectEditorDialog directly via single Connect app CTA and lists Claude Code, Codex, and OpenCode without Desktop GUI', async () => {
    const origListApps = api.listExternalApps
    const origGetProfile = api.getProfile
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origExitAddress = api.exitAddress
    const origConnect = api.connectExternalApp
    resetExternalAppsCacheForTests()
    clearLastEditor()

    let connectCalls = 0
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
    api.connectExternalApp = async () => { connectCalls += 1; throw new Error('must not launch directly') }

    try {
      renderUi(h(ProfileTopBar, { profileId: profile.id, profile }))
      const openBtn = screen.getByRole('button', { name: 'Connect app' })
      assert.equal(screen.queryByRole('button', { name: 'Choose editor' }), null)
      await userClick(openBtn)
      assert.equal(connectCalls, 0)

      const claudeBtn = await screen.findByRole('button', { name: /Claude Code/ })
      assert.ok(screen.getByRole('button', { name: /Codex/ }))
      assert.ok(screen.getByRole('button', { name: /OpenCode/ }))
      assert.equal(screen.queryByRole('button', { name: /^Orca/ }), null)

      await userClick(claudeBtn)
      const backBtn = await screen.findByRole('button', { name: 'Back to apps' })
      assert.ok(backBtn.textContent?.includes('Claude Code'))
      assert.ok(await screen.findByRole('button', { name: 'Launch in Terminal' }))
    } finally {
      api.listExternalApps = origListApps
      api.getProfile = origGetProfile
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.exitAddress = origExitAddress
      api.connectExternalApp = origConnect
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

  it('shows Install & Launch instead of Launch in Terminal when CLI is not installed, installs + launches, and stays open on error', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origChangeHarness = api.changeHarness
    const origTerminalType = api.terminalType
    const origStartMachine = api.startMachine
    const origListProfiles = api.listProfiles
    let closed = 0
    let openedProviders = 0
    const changeCalls: [string, string, string][] = []
    const typed: [string, string][] = []
    const started: string[] = []

    const apps: ExternalAppView[] = [
      { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: false, directRemote: false },
      { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
    ]
    let failInstall = false
    api.listExternalApps = async () => apps
    api.listProjects = async () => []
    api.listProfiles = async () => []
    api.harnesses = async () => harnessesView([
      harnessRow('claude-code', 'Claude Code', '2.1.0'),
      harnessRow('opencode', 'OpenCode', null),
    ])
    api.changeHarness = async (id, harness, action) => {
      changeCalls.push([id, harness, action])
      if (failInstall) throw new Error('offline exit')
      return harnessesView([
        harnessRow('claude-code', 'Claude Code', '2.1.0'),
        harnessRow('opencode', 'OpenCode', '2.2.5'),
      ])
    }
    api.terminalType = async (id, text) => { typed.push([id, text]) }
    api.startMachine = async id => { started.push(id) }

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile(), open: true,
        onClose: () => { closed += 1 },
        onOpenProviders: () => { openedProviders += 1 },
      }))

      // Installed CLI (Claude Code): Launch in Terminal renders, Install & Launch does NOT.
      await userClick(await screen.findByRole('button', { name: /Claude Code/ }))
      await screen.findByRole('button', { name: 'Launch in Terminal' })
      assert.equal(screen.queryByRole('button', { name: /Install & Launch/ }), null)
      assert.equal(screen.queryByRole('button', { name: 'Configure → AI Agents' }), null)

      // Not-installed CLI (OpenCode) is dimmed/disabled in the picker with a 1-click AI Agents button.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      const openCodeRow = await screen.findByRole('button', { name: /OpenCode/ }) as HTMLButtonElement
      assert.equal(openCodeRow.disabled, true)
      assert.ok(screen.getByText('Install OpenCode in AI Agents first'))
      await userClick(screen.getByRole('button', { name: 'AI Agents' }))
      assert.equal(closed, 1)
      assert.equal(openedProviders, 1)

      // Opening directly on a not-installed CLI shows Install & Launch + Configure → AI Agents.
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile(), open: true, initialAppId: 'opencode',
        onClose: () => { closed += 1 },
        onOpenProviders: () => { openedProviders += 1 },
      }))
      const installBtn = await screen.findByRole('button', { name: 'Install & Launch OpenCode' })
      assert.equal(screen.queryByRole('button', { name: 'Launch in Terminal' }), null)
      assert.equal(screen.queryByText('External terminal'), null)
      assert.ok(screen.getByText('OpenCode CLI is not installed in this profile yet. Install it to launch directly in the terminal.'))

      // Install failure stays open inside the dialog without opening a broken terminal.
      failInstall = true
      await userClick(installBtn)
      await waitFor(() => assert.deepEqual(changeCalls, [['work', 'opencode', 'install']]))
      assert.equal(closed, 1)
      assert.deepEqual(typed, [])
      assert.ok(await screen.findByRole('button', { name: 'Install & Launch OpenCode' }))

      // Successful install calls changeHarness('install') then launches in built-in terminal and closes.
      failInstall = false
      await userClick(screen.getByRole('button', { name: 'Install & Launch OpenCode' }))
      await waitFor(() => assert.deepEqual(typed, [['work', 'cd /home/dev && opencode\r']]))
      assert.equal(closed, 2)
      assert.deepEqual(started, [])

      // Configure → AI Agents navigates directly when clicked.
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ id: 'work-2' }), open: true, initialAppId: 'opencode',
        onClose: () => { closed += 1 },
        onOpenProviders: () => { openedProviders += 1 },
      }))
      await userClick(await screen.findByRole('button', { name: 'Configure → AI Agents' }))
      assert.equal(closed, 3)
      assert.equal(openedProviders, 2)

      // Stopped profile delegates VM start to changeHarness (no premature startMachine call).
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ id: 'stopped-2', state: 'stopped' }), open: true, initialAppId: 'opencode',
        onClose: () => { closed += 1 },
      }))
      await userClick(await screen.findByRole('button', { name: 'Install & Launch OpenCode' }))
      await waitFor(() => assert.deepEqual(changeCalls.at(-1), ['stopped-2', 'opencode', 'install']))
      assert.deepEqual(started, [], 'must not call startMachine before changeHarness')
      assert.equal(closed, 4)
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.changeHarness = origChangeHarness
      api.terminalType = origTerminalType
      api.startMachine = origStartMachine
      api.listProfiles = origListProfiles
    }
  })

  it('shows disabled Checking… while harnesses load, calm notice when agentsEnabled=false, and guards starting + SSH config', async () => {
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
    let resolveHarnesses: ((v: HarnessesView) => void) | null = null

    api.listExternalApps = async () => [
      { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
    ]
    api.listProjects = async () => []
    api.harnesses = () => {
      harnessCalls += 1
      return new Promise<HarnessesView>(resolve => { resolveHarnesses = resolve })
    }
    api.terminalType = async (id, text) => { typed.push([id, text]) }
    api.startMachine = async id => { started.push(id) }
    api.setSshConfig = async on => { sshEnabledCalls.push(on); return {} as Awaited<ReturnType<typeof api.setSshConfig>> }
    clipboard.write = async () => {}

    try {
      // 1) agentsEnabled=false: calm notice, no harnesses fetch, no Launch in Terminal or broken SSH copy row.
      const view = renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({
          id: 'clean-1', sshAlias: 'anclav-clean-1', state: 'running', agentsEnabled: false, sshConfigEnabled: false,
        }),
        open: true,
        initialAppId: 'opencode',
        onClose: () => {},
        onOpenProviders: () => {},
      }))

      assert.ok(await screen.findByText('AI Agents module is turned off for this profile. Turn it on in Modules to use OpenCode CLI.'))
      assert.equal(harnessCalls, 0)
      assert.equal(screen.queryByRole('button', { name: 'Launch in Terminal' }), null)
      assert.equal(screen.queryByText('External terminal'), null)
      assert.equal(screen.queryByRole('button', { name: 'Configure → AI Agents' }), null)

      // 2) agentsEnabled=true while harnesses query is in flight: disabled Checking… button.
      view.rerender(h(ConnectEditorDialog, {
        profile: sampleProfile({
          id: 'starting-1', sshAlias: 'anclav-starting-1', state: 'starting', agentsEnabled: true, sshConfigEnabled: false,
        }),
        open: true,
        initialAppId: 'opencode',
        onClose: () => {},
        onOpenProviders: () => {},
      }))
      const checkingBtn = await screen.findByRole('button', { name: 'Checking…' }) as HTMLButtonElement
      assert.equal(checkingBtn.disabled, true)
      assert.equal(screen.queryByRole('button', { name: 'Launch in Terminal' }), null)

      // 3) Harnesses resolve as installed: External terminal copy auto-enables ~/.ssh/config, starting skips startMachine.
      resolveHarnesses?.(harnessesView([harnessRow('opencode', 'OpenCode', '2.2.5')]))
      await screen.findByRole('button', { name: 'Launch in Terminal' })
      await userClick(screen.getByRole('button', { name: /Copy ssh -t anclav-starting-1/ }))
      await waitFor(() => assert.deepEqual(sshEnabledCalls, [true]))

      await userClick(screen.getByRole('button', { name: 'Launch in Terminal' }))
      await waitFor(() => assert.deepEqual(typed, [['starting-1', 'cd /home/dev && opencode\r']]))
      assert.deepEqual(started, [])

      // 4) harnesses failure shows calm retry fallback (never Install & Launch), and Retry recovers.
      let failFetch = true
      api.harnesses = async () => {
        if (failFetch) throw new Error('ipc failed')
        return harnessesView([harnessRow('opencode', 'OpenCode', '2.2.5')])
      }
      view.rerender(h(ConnectEditorDialog, {
        profile: sampleProfile({ id: 'err-1', state: 'running', agentsEnabled: true }),
        open: true,
        initialAppId: 'opencode',
        onClose: () => {},
        onOpenProviders: () => {},
      }))
      assert.ok(await screen.findByText('Could not check whether OpenCode CLI is installed in this profile.'))
      assert.equal(screen.queryByRole('button', { name: /Install & Launch/ }), null)
      assert.equal(screen.queryByRole('button', { name: 'Launch in Terminal' }), null)

      failFetch = false
      await userClick(screen.getByRole('button', { name: 'Retry' }))
      assert.ok(await screen.findByRole('button', { name: 'Launch in Terminal' }))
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
