/* SettingsPage → General error handling & Keyboard shortcut icon map coverage. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { McpSection } from '../src/features/settings/components/McpSection.tsx'
import { SshSettings } from '../src/features/settings/components/ProfileSections.tsx'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { KeyboardSettings } from '../src/features/settings/components/SystemSections.tsx'
import { searchSections, SETTINGS_GROUPS } from '../src/features/settings/model.ts'
import { api, type AppSettings, type ServerView } from '../src/shared/api.ts'
import { KEY_ACTIONS } from '../src/shared/lib/keybindings.ts'
import { clearSpotlight, requestSpotlight } from '../src/shared/lib/spotlight.ts'
import { removeStored, STORAGE_KEYS } from '../src/shared/storage.ts'

const saved = {
  appSettings: api.appSettings,
  setToolAskAlert: api.setToolAskAlert,
  setSshNoAutostart: api.setSshNoAutostart,
  listServers: api.listServers,
  discoverSshServers: api.discoverSshServers,
  nativeHostStatus: api.nativeHostStatus,
  listProxies: api.listProxies,
  getDefaultEntry: api.getDefaultEntry,
  secretStore: api.secretStore,
  listMcpClients: api.listMcpClients,
}

afterEach(() => {
  Object.assign(api, saved)
  clearSpotlight()
  removeStored(STORAGE_KEYS.labsRemoteServers)
  window.location.hash = ''
})

function sampleSettings(): AppSettings {
  return {
    menuBarIcon: true,
    toolAskAlert: 'notify',
    idle: { minutes: 30, memoryMib: 0 },
    updateHarnesses: false,
    image: { version: '1.0.0', built: '2026-12-01', sizeMib: 512, kernel: '6.12' },
    oldImages: [],
    ssh: { managed: false, path: '~/.ssh/config' },
    privacy: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
    about: { version: '0.1.0', build: 'test' },
  }
}

describe('SettingsPage General error state', () => {
  it('keeps Language usable and replaces the MenuBar skeleton with an inline Retry when appSettings fails', async () => {
    window.location.hash = '#settings/general'
    let attempt = 0
    api.appSettings = async () => {
      attempt += 1
      if (attempt === 1) throw new Error('settings store locked')
      return sampleSettings()
    }

    const { container } = renderUi(h(SettingsPage))

    await waitFor(() => assert.ok(screen.getByRole('alert')))
    assert.ok(screen.getByText(/settings store locked/))
    assert.ok(screen.getByRole('combobox', { name: 'Language' }))
    assert.equal(container.querySelector('[data-slot="skeleton"]'), null, 'must not remain stuck on a skeleton')

    await userClick(screen.getByRole('button', { name: 'Retry' }))
    const toggle = await screen.findByRole('switch', { name: 'Show the icon in the system tray' })
    assert.ok(toggle)
  })

  it('persists Tool requests alert mode changes in Settings → General', async () => {
    window.location.hash = '#settings/general'
    const calls: string[] = []
    api.appSettings = async () => sampleSettings()
    api.setToolAskAlert = async alert => {
      calls.push(alert)
      return { ...sampleSettings(), toolAskAlert: alert }
    }

    const { container } = renderUi(h(SettingsPage))
    await waitFor(() => assert.equal(
      container.querySelector('[data-tool-ask-status]')?.textContent,
      'Shows a system notification and a badge on the system tray icon.',
    ))

    await userClick(screen.getByRole('button', { name: 'Bring to front' }))
    await waitFor(() => assert.deepEqual(calls, ['focus']))
    await waitFor(() => assert.equal(
      container.querySelector('[data-tool-ask-status]')?.textContent,
      'Brings the anclav window to the front right away.',
    ))
  })
})

describe('KeyboardSettings shortcut icons', () => {
  it('renders a dedicated icon for every current keybinding action without falling back to KeyboardIcon', () => {
    const { container } = renderUi(h(KeyboardSettings))
    const rows = container.querySelectorAll('[data-slot="settings-row"]')
    assert.equal(rows.length, KEY_ACTIONS.length)
    assert.equal(container.querySelector('.lucide-keyboard'), null, 'no action should fall back to KeyboardIcon')
  })
})

describe('Integrations search & SshSettings', () => {
  it('matches external agent manager keywords in Integrations search', () => {
    for (const q of ['orca', 't3', 'opencode', 'herdr', 'claude desktop']) {
      const hits = searchSections(q).map(s => s.id)
      assert.ok(hits.includes('integrations'), `expected "${q}" to find integrations, got ${hits.join(', ')}`)
    }
  })

  it('shows Wake-on-SSH description and App Translocation warning when translocated', () => {
    renderUi(h(SshSettings, {
      value: {
        writeConfig: false,
        noAutostart: false,
        configPath: '~/.ssh/config',
        includeLine: 'Include ~/.anclav/ssh_config',
        temporaryPlace: 'appTranslocated',
      },
      onChange: () => {},
    }))
    assert.ok(screen.getByText(/anclav-<id> SSH hosts/))
    assert.ok(screen.getByText(/App Translocation/))
  })

  it('persists the SSH no-autostart switch in SshSettings', async () => {
    const calls: boolean[] = []
    const updates: AppSettings[] = []
    api.setSshNoAutostart = async on => {
      calls.push(on)
      return {
        ...sampleSettings(),
        ssh: { writeConfig: true, noAutostart: on, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
      }
    }
    renderUi(h(SshSettings, {
      value: {
        writeConfig: true,
        noAutostart: false,
        configPath: '~/.ssh/config',
        includeLine: 'Include ~/.anclav/ssh_config',
      },
      onChange: next => { updates.push(next) },
    }))
    const sw = screen.getByRole('switch', { name: "Don't start the VM on SSH connection" })
    assert.equal(sw.getAttribute('aria-checked'), 'false')
    await userClick(sw)
    await waitFor(() => assert.deepEqual(calls, [true]))
    assert.equal(updates[0]?.ssh.noAutostart, true)
  })

  it('offers no path to copy for MCP while the app runs from a temporary place, and says why', async () => {
    api.listMcpClients = async () => []
    const ssh = (temporaryPlace: AppSettings['ssh']['temporaryPlace']): AppSettings['ssh'] => ({
      writeConfig: false, configPath: '~/.ssh/config', includeLine: '', temporaryPlace, integrationsOff: true,
      integrationsByHand: ['OpenCode'],
    })
    const view = renderUi(h(McpSection, { enabled: false, cliPath: '/tmp/.mount_x/usr/bin/anclav', ssh: ssh('appImageShared'), onChange: () => {} }))
    await waitFor(() => assert.ok(screen.getByText(/folder other people on this computer can change/)))
    assert.ok(screen.getByText(/were turned off/))
    assert.ok(screen.getByText(/anclav connection in OpenCode names a path that no longer works/))
    assert.equal(screen.queryByText('Manual config'), null)
    view.unmount()

    renderUi(h(McpSection, { enabled: false, cliPath: '/home/me/.local/share/anclav/cli', ssh: ssh(null), onChange: () => {} }))
    assert.ok(screen.getByText('Manual config'))
    assert.equal(screen.queryByText(/were turned off/), null)
  })
})

describe('Settings 8-section single-word nav & Advanced flows', () => {
  it('renders 8 single-word sections in 2 groups and opens #settings/terminal directly with Advanced collapsed', async () => {
    assert.equal(SETTINGS_GROUPS.length, 2)
    assert.deepEqual(SETTINGS_GROUPS.map(g => g.items.length), [4, 4])

    window.location.hash = '#settings/terminal'
    api.appSettings = async () => sampleSettings()
    const { container } = renderUi(h(SettingsPage))

    assert.equal(container.querySelectorAll('[data-settings-section]').length, 8)
    assert.equal(window.location.hash, '#settings/terminal')

    const advBtn = await screen.findByRole('button', { name: /Advanced/ })
    assert.equal(advBtn.getAttribute('aria-expanded'), 'false')
    await userClick(advBtn)
    assert.equal(advBtn.getAttribute('aria-expanded'), 'true')
    assert.ok(screen.getByText('Scrollback'))
  })

  it('tucks EntryDefaultSection under Advanced routing on #settings/network, shows IP quality keys, and moves Secret Store to #settings/security', async () => {
    api.appSettings = async () => sampleSettings()
    api.listProxies = async () => []
    api.getDefaultEntry = async () => ({ kind: 'off', hasPassword: false })
    api.secretStore = async () => ({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })

    window.location.hash = '#settings/network'
    const first = renderUi(h(SettingsPage))
    assert.ok(await screen.findByRole('heading', { name: 'IP quality' }))
    assert.equal(screen.queryByRole('heading', { name: 'Secret Store' }), null)
    assert.equal(screen.queryByRole('heading', { name: 'Entry hop' }), null)
    await userClick(screen.getByRole('button', { name: 'Advanced routing' }))
    assert.ok(await screen.findByRole('heading', { name: 'Entry hop' }))
    first.unmount()

    window.location.hash = '#settings/security'
    const sec = renderUi(h(SettingsPage))
    assert.ok(await screen.findByRole('heading', { name: 'Secret Store' }))
    sec.unmount()

    window.location.hash = '#settings/entry'
    renderUi(h(SettingsPage))
    assert.ok(await screen.findByRole('heading', { name: 'Entry hop' }))
  })

  it('shows Browser extension without a Preview mark, defaults Remote Servers off when empty, auto-enables with existing servers, and auto-expands on spotlight', async () => {
    api.appSettings = async () => sampleSettings()
    api.discoverSshServers = async () => []
    api.nativeHostStatus = async () => ({
      cliReady: true,
      wrapperInstalled: false,
      extensionAvailable: true,
      extensionDisplayPath: '/app/extension',
      defaultFirefoxId: 'transfer@anclav.dev',
      allowedIds: [],
      browsers: [],
    })

    // Empty servers -> Remote Servers starts off; toggling persists and reveals ServerSettings.
    api.listServers = async () => []
    window.location.hash = '#settings/integrations'
    const empty = renderUi(h(SettingsPage))
    assert.ok(await screen.findByRole('heading', { level: 2, name: 'Browser extension' }))
    assert.equal(screen.queryByText('Preview'), null, 'the extension is no preview: it updates itself')
    const labSwitch = screen.getByRole('switch', { name: 'Remote Servers' })
    assert.equal(labSwitch.getAttribute('aria-checked'), 'false')
    assert.equal(screen.queryByRole('heading', { name: 'Servers' }), null)
    await userClick(labSwitch)
    assert.ok(await screen.findByRole('heading', { name: 'Servers' }))
    empty.unmount()

    // Existing servers with no stored override -> auto-enables so setups never disappear.
    removeStored(STORAGE_KEYS.labsRemoteServers)
    api.listServers = async () => [{
      id: 'srv-1', name: 'Box 1', host: '10.0.0.1', port: 22, user: 'anclav',
      isRoot: false, usable: true, autoStart: false, profiles: [],
      route: { kind: 'system' }, health: { state: 'unchecked', problems: [] },
    } as unknown as ServerView]
    const existing = renderUi(h(SettingsPage))
    assert.ok(await screen.findByRole('heading', { name: 'Servers' }))
    existing.unmount()

    // Explicitly disabled + settings:servers spotlight -> auto-expands and spotlights ServerSettings.
    api.listServers = async () => []
    window.location.hash = '#settings/servers'
    requestSpotlight('settings:servers')
    const spotlit = renderUi(h(SettingsPage))
    await waitFor(() => {
      const el = spotlit.container.querySelector('[data-spotlight-target="settings:servers"]')
      assert.ok(el)
      assert.equal(el.getAttribute('data-spotlight'), 'active')
    })
  })
})
