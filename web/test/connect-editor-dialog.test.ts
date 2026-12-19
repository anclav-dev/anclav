/* ConnectEditorDialog and ProjectsSection «Open in…»: guided two-step flow
   for AI managers, AI IDEs, and code editors, live folder switching, inline
   folder addition, quick SSH copy actions, and cancellation guards. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import {
  api, type ConnectExternalResult, type ExternalAppView, type HarnessRow, type HarnessesView,
  type ProfileDetail, type ProjectView,
} from '../src/shared/api.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { ProjectsSection } from '../src/features/profile/ProjectsSection.tsx'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work', name: 'Work', state: 'stopped', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 2, browserCap: 'notInstalled', sshAlias: 'anclav-work', sshConfigEnabled: false,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    exitPin: { mode: 'off' }, components: [], stale: false, exitChanged: false, outdated: false,
    device: { hostname: 'debian-1a2b', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8', mac: '52:54:00:01:02:03', machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001' },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false }, privacy: { presets: [], blocked: [] },
    sizes: { maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192, minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072 },
    ...overrides,
  }
}

function sampleProject(name: string, state: ProjectView['state'] = 'synced', files = 80): ProjectView {
  return {
    name, hostPath: `/Users/you/code/${name}`, guestPath: `/home/dev/work/${name}`, ignore: [],
    state, pending: 0, files, conflicts: [], conflictCount: 0, heldBack: [], heldBackCount: 0,
    guestKept: [], guestKeptCount: 0, toReview: [], toReviewCount: 0, notSynced: 0, putBack: 0,
  }
}

const sampleProjects: ProjectView[] = [sampleProject('api', 'synced', 120), sampleProject('web')]

const VALID_PNG_DATA_URL = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='

const sampleApps: ExternalAppView[] = [
  { id: 't3code', title: 'T3 Code', kind: 'manager', installed: true, directRemote: false, iconDataUrl: VALID_PNG_DATA_URL },
  { id: 'orca', title: 'Orca', kind: 'manager', installed: true, directRemote: false, iconDataUrl: 'https://evil.example/icon.png' },
  { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
  { id: 'antigravity', title: 'Antigravity', kind: 'editor', installed: true, directRemote: true, iconDataUrl: VALID_PNG_DATA_URL },
  { id: 'vscodium', title: 'VSCodium', kind: 'editor', installed: true, directRemote: true },
  { id: 'vscode', title: 'VS Code', kind: 'editor', installed: false, directRemote: true },
  { id: 'zed', title: 'Zed', kind: 'editor', installed: false, directRemote: true },
]

const mgr = (id: string, title: string, iconDataUrl?: string): ExternalAppView => ({
  id, title, kind: 'manager', installed: true, directRemote: false, ...(iconDataUrl ? { iconDataUrl } : {}),
})

const allManagers: ExternalAppView[] = [
  mgr('t3code', 'T3 Code', VALID_PNG_DATA_URL), mgr('orca', 'Orca'), mgr('herdr', 'herdr'),
  mgr('opencode', 'OpenCode'), mgr('claude', 'Claude Desktop'), mgr('codex', 'Codex'),
  mgr('cmux', 'cmux'), mgr('superset', 'Superset'),
]

async function pickFolder(optionName: string) {
  const trigger = screen.getByRole('combobox', { name: 'Choose a folder in the machine' })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const option = await screen.findByRole('option', { name: optionName })
  await userPress(option)
}

function stepTexts(): string[] {
  return [...document.querySelectorAll('ol li > span:last-child')].map(el => el.textContent?.trim() ?? '')
}

function allHarnessesInstalled(): HarnessesView {
  const row = (id: string, title: string): HarnessRow => ({
    id, title, version: '1.0.0', installed: '1.0.0', outdated: false, update: 'latest',
    providers: [], signsIn: false, login: `${id} login`, headlessLogin: null,
    tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
  })
  return {
    harnesses: [row('claude-code', 'Claude Code'), row('codex', 'Codex'), row('opencode', 'OpenCode')],
    providers: [], endpoints: [], claudeCode: null, variables: [],
  }
}

describe('ConnectEditorDialog', () => {
  it('launches directRemote IDEs in 1 click, opens their guides via ?, and launches with live folder', async () => {
    const origListApps = api.listExternalApps
    const origConnect = api.connectExternalApp
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const connectCalls: [string, string, string | null | undefined][] = []
    let closed = false
    let updated: ProfileDetail | null = null

    api.listExternalApps = () => Promise.resolve(sampleApps)
    api.listProjects = () => Promise.resolve(sampleProjects)
    api.harnesses = () => Promise.resolve(allHarnessesInstalled())
    api.connectExternalApp = (profileId, appId, guestPath) => {
      connectCalls.push([profileId, appId, guestPath])
      return Promise.resolve<ConnectExternalResult>({
        sshAlias: 'anclav-work', guestPath: guestPath ?? '/home/dev',
        sshEnabled: true, launched: true, directRemote: true,
      })
    }

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ sshConfigEnabled: false }), open: true,
        onClose: () => { closed = true }, onProfileChange: p => { updated = p },
      }))
      await waitFor(() => assert.ok(screen.getByText('Antigravity')))
      assert.ok(screen.getByText('AI IDE · built-in agent chat over SSH'))
      assert.ok(screen.getByText('Code editor · run agents in the SSH terminal'))
      assert.ok(screen.getAllByText('AI manager · SSH workspace and agents').length >= 1)
      assert.ok(screen.getByText('Run claude, opencode, or codex in the machine'))
      assert.ok(screen.getByText('CLI in machine · runs in Terminal or SSH'))
      assert.ok(screen.getByText('Not installed: VS Code, Zed'))
      // Clicking the ? help button opens the AI IDE 3-step guide without launching yet.
      await userClick(screen.getByRole('button', { name: 'How to use Antigravity' }))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Back to apps' })))
      assert.equal(screen.queryByText('Connect Antigravity'), null)
      assert.equal(screen.queryByRole('button', { name: 'All apps' }), null)
      assert.equal(screen.queryByRole('button', { name: 'Open AI Agents' }), null)
      assert.equal(screen.getByRole('button', { name: 'Open Antigravity' }).textContent?.trim(), 'Open')
      assert.deepEqual(connectCalls, [], 'clicking ? guide button must not launch immediately')
      assert.equal(document.querySelectorAll('ol li').length, 3)
      assert.ok(document.querySelector('ol')?.className.includes('select-text'))
      assert.ok(stepTexts().includes(
        'Use the built-in agent chat in Antigravity, or open its terminal (Ctrl+`) and run claude, opencode, or codex. Files, commands, and sign-in links stay inside this machine.',
      ))
      assert.ok(document.querySelectorAll('.guide-chip-accent').length >= 1)
      assert.ok(document.querySelectorAll('.guide-chip').length >= 3)

      // Go back and open VSCodium's guide via ?, switch folder, then launch.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      await waitFor(() => assert.ok(screen.getByText('VSCodium')))
      await userClick(screen.getByRole('button', { name: 'How to use VSCodium' }))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Open VSCodium' })))
      assert.deepEqual(connectCalls, [])
      assert.equal(document.querySelectorAll('ol li').length, 3)
      assert.ok(stepTexts().includes(
        'Open the integrated terminal in VSCodium (Ctrl+`) and run claude, opencode, or codex, or install an AI agent extension into the anclav-work SSH environment.',
      ))
      await pickFolder('web')
      await waitFor(() => assert.ok(stepTexts().includes('Click Open above. It connects over SSH to anclav-work and opens /home/dev/work/web inside this machine.')))
      await userClick(screen.getByRole('button', { name: 'Open VSCodium' }))
      await waitFor(() => assert.deepEqual(connectCalls, [['work', 'vscodium', '/home/dev/work/web']]))
      assert.ok(await screen.findByText('Opened in VSCodium — open its terminal (Ctrl+`) and run claude, opencode, or codex'))
      assert.equal(updated?.sshConfigEnabled, true)
      assert.equal(closed, false)

      // Going back and clicking a directRemote IDE row launches immediately in 1 click.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      await userClick(screen.getByRole('button', { name: /^Antigravity/ }))
      await waitFor(() => assert.deepEqual(connectCalls, [['work', 'vscodium', '/home/dev/work/web'], ['work', 'antigravity', '/home/dev/work/web']]))
    } finally {
      api.listExternalApps = origListApps
      api.connectExternalApp = origConnect
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
    }
  })

  it('renders real PNG iconDataUrl images and safely falls back to SVG for invalid icon URLs', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    api.listExternalApps = () => Promise.resolve([
      { id: 't3code', title: 'T3 Code', kind: 'manager', installed: true, directRemote: false, iconDataUrl: VALID_PNG_DATA_URL },
      { id: 'orca', title: 'Orca', kind: 'manager', installed: true, directRemote: false, iconDataUrl: 'javascript:alert(1)' },
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true, iconDataUrl: 'data:image/svg+xml;base64,PHN2Zz4=' },
    ])
    api.listProjects = () => Promise.resolve([])

    try {
      renderUi(h(ConnectEditorDialog, { profile: sampleProfile(), open: true, onClose: () => {} }))
      await waitFor(() => assert.ok(screen.getByText('T3 Code')))
      const t3Btn = screen.getByRole('button', { name: /T3 Code/ })
      const orcaBtn = screen.getByRole('button', { name: /Orca/ })
      const cursorBtn = screen.getByRole('button', { name: /^Cursor/ })

      assert.equal(t3Btn.querySelector('img')?.getAttribute('src'), VALID_PNG_DATA_URL)
      assert.equal(orcaBtn.querySelector('img'), null)
      assert.ok(orcaBtn.querySelector('svg'))
      assert.equal(cursorBtn.querySelector('img'), null)
      assert.ok(cursorBtn.querySelector('svg'))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
    }
  })

  it('renders verified guides for all 8 AI managers (including T3 Code Antigravity + Node.js & Orca), keeps Open separate from Copy, and shows compact Open Providers link', async () => {
    const origListApps = api.listExternalApps
    const origConnect = api.connectExternalApp
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origWrite = clipboard.write
    const connectCalls: [string, string, string | null | undefined][] = []
    const copied: string[] = []
    let closed = false
    let openedProviders = 0

    api.listExternalApps = () => Promise.resolve(allManagers)
    api.listProjects = () => Promise.resolve(sampleProjects)
    api.harnesses = () => Promise.resolve(allHarnessesInstalled())
    api.connectExternalApp = (profileId, appId, guestPath) => {
      connectCalls.push([profileId, appId, guestPath])
      return Promise.resolve<ConnectExternalResult>({
        sshAlias: 'anclav-work', guestPath: guestPath ?? '/home/dev',
        sshEnabled: true, launched: true, directRemote: false,
      })
    }
    clipboard.write = text => { copied.push(text); return Promise.resolve() }

    const expected: { title: string; count: number; step: string; extraStep?: string; command?: string }[] = [
      { title: 'T3 Code', count: 5, step: 'Click Open above, open Settings → Environments → Add environment → SSH, enter anclav-work, and save. First connect installs T3 Code\'s remote runtime inside this machine.', extraStep: 'Using Antigravity in T3 Code? Install Node.js in the machine once (sudo apt-get update && sudo apt-get install -y nodejs), then sign in under anclav-work → Providers. T3 Code keeps its own antigravity-acp session inside the machine, and the sign-in link opens in this profile\'s browser.' },
      { title: 'Orca', count: 4, step: 'Pick your agent in Orca. Claude Code, Codex, and OpenCode reuse /usr/local/bin and credentials from anclav. Antigravity (agy) uses Orca\'s own antigravity-acp session inside the machine and signs in once through this profile\'s browser.' },
      { title: 'herdr', count: 4, step: 'Run claude, codex, or opencode in the workspace. They use /usr/local/bin and your anclav credentials, and sign-in links open in this profile\'s browser.', command: 'hc machine add anclav-work' },
      { title: 'OpenCode', count: 4, step: 'In OpenCode, choose SSH host anclav-work and open folder /home/dev/work/web.', extraStep: 'OpenCode uses the models and config inside this machine while provider keys stay on this computer. Any sign-in link opens in this profile\'s browser.', command: 'ssh anclav-work' },
      { title: 'Claude Code', count: 4, step: 'Claude Desktop drives Claude Code inside this machine with your anclav credentials. API keys stay off the machine disk, and sign-in links open in this profile\'s browser.' },
      { title: 'Codex', count: 4, step: 'Codex runs inside this machine from /usr/local/bin using your anclav credentials. API keys stay off the machine disk, and sign-in links open in this profile\'s browser.' },
      { title: 'cmux', count: 4, step: 'Click Open above, then run cmux ssh anclav-work to open a remote workspace on anclav-work.', command: 'cmux ssh anclav-work' },
      { title: 'Superset', count: 4, step: 'Superset runs agents inside this machine using /usr/local/bin and your anclav credentials. Sign-in links open in this profile\'s browser.' },
    ]

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ sshConfigEnabled: false }), open: true,
        initialGuestPath: '/home/dev/work/web',
        onClose: () => { closed = true }, onOpenProviders: () => { openedProviders += 1 },
      }))

      for (let i = 0; i < expected.length; i += 1) {
        const item = expected[i]!
        await waitFor(() => assert.ok(screen.getByText(item.title)))
        await userClick(screen.getByRole('button', { name: new RegExp(item.title) }))

        const backBtn = await screen.findByRole('button', { name: 'Back to apps' })
        assert.ok(backBtn.textContent?.includes(item.title))
        assert.equal(closed, false)
        assert.equal(document.querySelectorAll('ol li').length, item.count, `${item.title} has ${item.count} numbered steps`)
        const steps = stepTexts()
        assert.ok(steps.includes(item.step), `${item.title} missing expected step`)
        if (item.extraStep) assert.ok(steps.includes(item.extraStep), `${item.title} missing expected extraStep`)
        assert.equal(steps.some(s => s.includes('(not Local)')), false, `${item.title} must not contain confusing (not Local) jargon`)
        if (item.title === 'T3 Code') {
          assert.equal(steps.some(s => s.includes('OpenCode')), false, 'T3 Code guide must not claim OpenCode v2 works')
        }
        assert.equal(screen.queryByText(/Providers & keys are configured once/), null)

        if (item.title === 'T3 Code') {
          assert.deepEqual(connectCalls, [], 'selecting T3 Code does not launch yet')
          assert.ok(backBtn.querySelector('img'))
          assert.ok([...document.querySelectorAll('.guide-chip-accent')].some(el => el.textContent === 'anclav-work'))
          assert.ok([...document.querySelectorAll('.guide-chip-ui')].some(el => el.textContent === 'Settings → Environments → Add environment → SSH'))
          assert.ok([...document.querySelectorAll('.guide-chip')].some(el => el.textContent === '/home/dev/work/web'))
          const openBtn = screen.getByRole('button', { name: 'Open T3 Code' })
          assert.equal(openBtn.textContent?.trim(), 'Open')
          await userClick(openBtn)
          await waitFor(() => assert.deepEqual(connectCalls, [['work', 't3code', '/home/dev/work/web']]))
          assert.deepEqual(copied, [], 'clicking Open must not overwrite clipboard')
          await userClick(screen.getByRole('button', { name: 'Copy host' }))
          await waitFor(() => assert.deepEqual(copied, ['anclav-work']))
          const nodeCmd = 'sudo apt-get update && sudo apt-get install -y nodejs'
          await userClick(screen.getByRole('button', { name: nodeCmd }))
          await waitFor(() => assert.equal(copied.at(-1), nodeCmd))
        }
        if (item.command) {
          assert.ok(screen.getAllByText(item.command).length >= 1)
          await userClick(screen.getByRole('button', { name: `Copy ${item.command}` }))
          await waitFor(() => assert.equal(copied.at(-1), item.command))
        }
        if (i < expected.length - 1) await userClick(backBtn)
      }
      await userClick(screen.getByRole('button', { name: 'Open AI Agents' }))
      assert.equal(closed, true)
      assert.equal(openedProviders, 1)
    } finally {
      api.listExternalApps = origListApps
      api.connectExternalApp = origConnect
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      clipboard.write = origWrite
    }
  })

  it('switches target folder to Machine home (~) and supports inline Add folder…', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origListHostDirs = api.listHostDirs
    const origChooseHostDir = api.chooseHostDir
    const origAddProject = api.addProject

    api.listExternalApps = () => Promise.resolve(sampleApps)
    api.listProjects = () => Promise.resolve(sampleProjects)
    api.listHostDirs = () => Promise.resolve({
      current: '/Users/you/code', displayCurrent: '~/code', parent: '/Users/you', home: '/Users/you',
      quickRoots: [], entries: [{ name: 'newapp', path: '/Users/you/code/newapp', isGitRepo: true }], truncated: false,
    })
    api.chooseHostDir = () => Promise.resolve({ token: 'tok-1', path: '/Users/you/code/newapp', name: 'newapp' })
    api.addProject = () => Promise.resolve([...sampleProjects, sampleProject('newapp', 'off', 0)])

    try {
      renderUi(h(ConnectEditorDialog, { profile: sampleProfile(), open: true, onClose: () => {} }))
      await waitFor(() => assert.ok(screen.getByText('/home/dev/work/api')))

      await pickFolder('Machine home (~)')
      await waitFor(() => assert.ok(screen.getByText('/home/dev')))

      await userClick(screen.getByRole('button', { name: 'Add folder…' }))
      await waitFor(() => assert.ok(screen.getByText('newapp')))
      await userClick(screen.getByText('newapp'))
      await userClick(screen.getByRole('button', { name: 'Add project' }))
      await waitFor(() => assert.ok(screen.getByText('/home/dev/work/newapp')))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.listHostDirs = origListHostDirs
      api.chooseHostDir = origChooseHostDir
      api.addProject = origAddProject
    }
  })

  it('opens pre-selected to the project guestPath from ProjectsSection «Open in…»', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    api.listExternalApps = () => Promise.resolve(sampleApps)
    api.listProjects = () => Promise.resolve(sampleProjects)

    try {
      renderUi(h(ProjectsSection, {
        profileId: 'work', running: true, profile: sampleProfile(), onTerminal: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByText('web')))
      const openButtons = screen.getAllByRole('button', { name: 'Open in…' })
      assert.equal(openButtons.length, 2, 'Open in… is directly visible on every project row')
      await userClick(openButtons[1]!)
      await waitFor(() => assert.ok(screen.getByText('Connect external app')))
      assert.ok(screen.getByText('/home/dev/work/web'))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
    }
  })

  it('does not fetch projects or subscribe while closed, and hides wake-on-SSH note on remote profiles', async () => {
    const origListProjects = api.listProjects
    const origOnProjects = api.onProjects
    const origListApps = api.listExternalApps
    let listCalls = 0
    let subCalls = 0
    api.listProjects = () => { listCalls += 1; return Promise.resolve([]) }
    api.onProjects = () => { subCalls += 1; return () => {} }
    api.listExternalApps = () => Promise.resolve(sampleApps)

    try {
      const view = renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ location: 'server' }), open: false, onClose: () => {},
      }))
      assert.equal(listCalls, 0)
      assert.equal(subCalls, 0)

      view.rerender(h(ConnectEditorDialog, {
        profile: sampleProfile({ location: 'server' }), open: true, onClose: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByText('Connect external app')))
      assert.equal(listCalls, 1)
      assert.equal(subCalls, 1)
      assert.equal(
        screen.queryByText('If the machine is stopped, connecting over SSH starts it automatically.'),
        null,
      )
    } finally {
      Object.assign(api, { listProjects: origListProjects, onProjects: origOnProjects, listExternalApps: origListApps })
    }
  })

  it('ignores late connectExternalApp response if dialog closes or navigates back while in flight', async () => {
    const saved = { listExternalApps: api.listExternalApps, connectExternalApp: api.connectExternalApp, listProjects: api.listProjects }
    const resolvers: ((res: ConnectExternalResult) => void)[] = []
    let changedCount = 0

    api.listExternalApps = () => Promise.resolve(sampleApps)
    api.listProjects = () => Promise.resolve([])
    api.connectExternalApp = () => new Promise<ConnectExternalResult>(resolve => { resolvers.push(resolve) })

    try {
      const view = renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ sshConfigEnabled: false }), open: true,
        onClose: () => {}, onProfileChange: () => { changedCount += 1 },
      }))
      await waitFor(() => assert.ok(screen.getByText('T3 Code')))
      await userClick(screen.getByRole('button', { name: /T3 Code/ }))
      await userClick(await screen.findByRole('button', { name: 'Open T3 Code' }))

      // Navigate back while first RPC is in flight.
      await userClick(screen.getByRole('button', { name: 'Back to apps' }))
      resolvers[0]!({ sshAlias: 'anclav-work', guestPath: '/home/dev', sshEnabled: true, launched: true, directRemote: false })
      await new Promise(resolve => setTimeout(resolve, 20))
      assert.equal(changedCount, 0)

      // Open guide again, launch, then close dialog while second RPC is in flight.
      await userClick(screen.getByRole('button', { name: /T3 Code/ }))
      await userClick(await screen.findByRole('button', { name: 'Open T3 Code' }))
      view.rerender(h(ConnectEditorDialog, {
        profile: sampleProfile({ sshConfigEnabled: false }), open: false,
        onClose: () => {}, onProfileChange: () => { changedCount += 1 },
      }))
      resolvers[1]!({ sshAlias: 'anclav-work', guestPath: '/home/dev', sshEnabled: true, launched: true, directRemote: false })
      await new Promise(resolve => setTimeout(resolve, 20))
      assert.equal(changedCount, 0)
    } finally {
      Object.assign(api, saved)
    }
  })
})
