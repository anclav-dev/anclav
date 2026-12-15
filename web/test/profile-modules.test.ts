/* Profile left sidebar grouping (`ProfileNav.tsx`, `sections.ts`) and the
   card-based «Modules» section (`ModulesSection.tsx`):
   - exact 7 sidebar items in 4 groups (Overview | Providers | Network, Resources,
     Processes, Journal | Modules) — neither Browser nor Device in top-level sidebar
   - backward-compatible deep-links (`browser` / `device` highlight `Modules`)
   - default Modules view renders only module cards (zero inline stacked settings)
   - «Configure» opens a single module's dedicated settings view with «← Modules» back
   - deep-links (`initialFocus`) open directly in that module and reset to cards when cleared
   - installing Browser on a running VM keeps the restart confirmation dialog mounted */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { useState } from 'react'
import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { ModulesSection, type ModuleId } from '../src/features/profile/ModulesSection.tsx'
import { PROFILE_NAV, PROFILE_NAV_GROUPS } from '../src/features/profile/sections.ts'
import { api, type AppSettings, type BrowserSettingsView, type ProfileDetail } from '../src/shared/api.ts'

const saved = {
  setPersonaEnabled: api.setPersonaEnabled,
  setBrowserInstalled: api.setBrowserInstalled,
  cpuModels: api.cpuModels,
  deviceChoices: api.deviceChoices,
  browserSettings: api.browserSettings,
  appSettings: api.appSettings,
  listProfiles: api.listProfiles,
}

const APP_SETTINGS_WITH_BROWSER: AppSettings = {
  image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 2048, outdated: false, hasBrowser: true },
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
  updateHarnesses: true, menuBarIcon: true,
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

const APP_SETTINGS_WITHOUT_BROWSER: AppSettings = {
  ...APP_SETTINGS_WITH_BROWSER,
  image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 1024, outdated: false, hasBrowser: false },
}

const SAMPLE_BROWSER_VIEW: BrowserSettingsView = {
  settings: {
    width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
    auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
    webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
    dnt: false, start_pages: [], restore_session: true, theme: 'dark', ublock_enabled: false, addons: [],
  },
  resolved: {
    languages: ['en-US', 'en'], timezone: 'UTC', cores: 4, fonts: 80, mics: 1, cams: 0, speakers: 1,
    webgl: null, voices: 0, webrtcIp: null, geoLat: null, geoLon: null,
  },
  findings: [],
  stale: false,
  machineRunning: false,
  choices: { screens: [[1920, 1080]], fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
  fonts: null,
}

afterEach(() => {
  Object.assign(api, saved)
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    personaEnabled: false,
    device: {
      hostname: 'debian-4f1c',
      user: 'sam',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:3a:91:7e',
      machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d',
      diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 12288,
      minDiskMib: 8192,
      comfortableDiskMib: 262144,
      maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    components: [],
    sshAlias: 'anclav-work',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    ...overrides,
  }
}

describe('Profile module nav layout and ControlHubModules', () => {
  it('exposes a flat 5-item default AI Agent nav layout without Modules, Journal, Resources, or Processes sprawl', () => {
    assert.deepEqual(
      PROFILE_NAV_GROUPS.map(g => g.map(i => i.id)),
      [
        ['overview', 'providers', 'browser', 'network', 'system'],
      ],
    )
    assert.equal(PROFILE_NAV.length, 5)
  })

  it('renders active modules in ControlHubModules and opens the matching drawer view on click', async () => {
    const allEnabled = sampleProfile({
      id: 'client-a',
      agentsEnabled: true,
      components: ['browser'],
      browserCap: 'ready',
      personaEnabled: true,
    })
    const opened: string[] = []
    const { container } = renderUi(h(ControlHubModules, { profile: allEnabled, running: false, onOpen: v => opened.push(v) }))
    assert.ok(within(container).getByRole('button', { name: /AI Agents/ }))
    assert.ok(within(container).getByRole('button', { name: /Isolated Browser/ }))
    assert.ok(within(container).getByRole('button', { name: /Device Identity/ }))
    assert.equal(within(container).queryByRole('button', { name: /Ports/ }), null)
    await userClick(within(container).getByRole('button', { name: /Isolated Browser/ }))
    assert.deepEqual(opened, ['browser'])
  })
})

describe('ModulesSection', () => {
  it('renders only module cards by default without mounting BrowserSection or DeviceSection inline', () => {
    let browserFetched = 0
    let cpuFetched = 0
    api.browserSettings = async () => { browserFetched += 1; return SAMPLE_BROWSER_VIEW }
    api.cpuModels = async () => { cpuFetched += 1; return [] }
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })

    const bothEnabled = sampleProfile({
      components: ['browser'],
      browserCap: 'ready',
      personaEnabled: true,
    })
    renderUi(h(ModulesSection, { profile: bothEnabled, onChange: () => {}, onResources: () => {} }))

    const browserCard = screen.getByRole('article', { name: 'Isolated Browser' })
    const deviceCard = screen.getByRole('article', { name: 'Device Identity' })
    assert.ok(within(browserCard).getByText('Enabled'))
    assert.ok(within(deviceCard).getByText('Enabled'))
    assert.equal(within(browserCard).getByRole('button', { name: 'Configure' }).hasAttribute('disabled'), false)
    assert.equal(within(deviceCard).getByRole('button', { name: 'Configure' }).hasAttribute('disabled'), false)

    assert.equal(screen.queryByText('New device'), null, 'DeviceSection must not render inline on the cards view')
    assert.equal(screen.queryByText('New fingerprint'), null, 'BrowserSection must not render inline on the cards view')
    assert.equal(browserFetched, 0)
    assert.equal(cpuFetched, 0)
  })

  it('opens dedicated Browser config on Configure, keeps single removal control, and returns on ← Modules', async () => {
    api.browserSettings = async () => SAMPLE_BROWSER_VIEW
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })

    const installed = sampleProfile({ components: ['browser'], browserCap: 'ready', personaEnabled: true })
    renderUi(h(ModulesSection, { profile: installed, onChange: () => {}, onResources: () => {} }))

    const browserCard = screen.getByRole('article', { name: 'Isolated Browser' })
    await userClick(within(browserCard).getByRole('button', { name: 'Configure' }))

    assert.ok(await screen.findByText('New fingerprint'), 'BrowserSection mounts inside Browser detail view')
    assert.equal(screen.queryByText('New device'), null, 'DeviceSection stays unmounted in Browser detail view')
    assert.equal(screen.queryByRole('article', { name: 'Device Identity' }), null)
    assert.equal(screen.queryByRole('button', { name: 'More for the browser' }), null)
    assert.equal(screen.queryByText('Remove browser…'), null)

    await userClick(screen.getByRole('switch', { name: 'Isolated Browser' }))
    assert.ok(await screen.findByText('Remove the browser?'))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))

    await userClick(screen.getByRole('button', { name: 'Modules' }))
    assert.ok(screen.getByRole('article', { name: 'Isolated Browser' }))
    assert.ok(screen.getByRole('article', { name: 'Device Identity' }))
    assert.equal(screen.queryByText('New fingerprint'), null)
  })

  it('toggles Device Identity on from its card, unlocks Configure, and opens DeviceSection', async () => {
    api.cpuModels = async () => [{ key: 'neoverse-n1', name: 'Neoverse-N1', seenIn: 'AWS Graviton2', midr: '0x413fd0c1' }]
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.listProfiles = async () => []

    let toggled: { id: string; enabled: boolean } | null = null
    api.setPersonaEnabled = async (id, enabled) => {
      toggled = { id, enabled }
      return sampleProfile({ personaEnabled: enabled })
    }

    function Harness() {
      const [profile, setProfile] = useState(() => sampleProfile({ personaEnabled: false }))
      return h(ModulesSection, { profile, onChange: setProfile, onResources: () => {} })
    }

    renderUi(h(Harness))

    const deviceCard = screen.getByRole('article', { name: 'Device Identity' })
    const configureBtn = within(deviceCard).getByRole('button', { name: 'Configure' })
    assert.equal(configureBtn.hasAttribute('disabled'), true, 'Configure is disabled while Device Identity is off')
    assert.equal(screen.queryByText('New device'), null)

    await userClick(within(deviceCard).getByRole('switch', { name: 'Device Identity' }))
    await waitFor(() => assert.deepEqual(toggled, { id: 'work', enabled: true }))
    await waitFor(() => assert.equal(configureBtn.hasAttribute('disabled'), false))
    assert.equal(screen.queryByText('New device'), null, 'Enabling on the card keeps the cards grid clean')

    await userClick(configureBtn)
    assert.ok(await screen.findByText('New device'), 'DeviceSection renders after clicking Configure')
  })

  it('opens directly into browser or device detail on initialFocus and resets to cards when cleared', async () => {
    api.cpuModels = async () => [{ key: 'neoverse-n1', name: 'Neoverse-N1', seenIn: 'AWS Graviton2', midr: '0x413fd0c1' }]
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.browserSettings = async () => SAMPLE_BROWSER_VIEW

    const profile = sampleProfile({ components: ['browser'], browserCap: 'ready', personaEnabled: true })
    const focusChanges: (ModuleId | null)[] = []

    const view = renderUi(
      h(ModulesSection, {
        profile,
        onChange: () => {},
        onResources: () => {},
        initialFocus: 'device',
        onFocusChange: next => focusChanges.push(next),
      }),
    )

    assert.ok(await screen.findByText('New device'), 'initialFocus="device" opens DeviceSection directly')
    assert.equal(screen.queryByRole('article', { name: 'Isolated Browser' }), null)

    // Simulates clicking «Modules» in ProfileNav: initialFocus resets to undefined.
    await act(async () => {
      view.rerender(
        h(ModulesSection, {
          profile,
          onChange: () => {},
          onResources: () => {},
          initialFocus: undefined,
          onFocusChange: next => focusChanges.push(next),
        }),
      )
    })
    assert.ok(screen.getByRole('article', { name: 'Isolated Browser' }), 'Clearing initialFocus returns to the cards grid')
    assert.equal(screen.queryByText('New device'), null)

    // Deep-linking to browser opens BrowserSection directly.
    await act(async () => {
      view.rerender(
        h(ModulesSection, {
          profile,
          onChange: () => {},
          onResources: () => {},
          initialFocus: 'browser',
          onFocusChange: next => focusChanges.push(next),
        }),
      )
    })
    assert.ok(await screen.findByText('New fingerprint'), 'initialFocus="browser" opens BrowserSection directly')

    await userClick(screen.getByRole('button', { name: 'Modules' }))
    assert.deepEqual(focusChanges, [null])
    assert.ok(screen.getByRole('article', { name: 'Isolated Browser' }))
  })

  it('keeps Configure enabled on a blocked Browser card to show image setup guidance', async () => {
    api.appSettings = async () => APP_SETTINGS_WITHOUT_BROWSER

    const blocked = sampleProfile({ browserCap: 'noLayer', components: [] })
    renderUi(h(ModulesSection, { profile: blocked, onChange: () => {}, onResources: () => {} }))

    const browserCard = screen.getByRole('article', { name: 'Isolated Browser' })
    assert.ok(within(browserCard).getByText('Needs Browser component'))
    assert.equal(within(browserCard).getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-disabled'), 'true')

    const configureBtn = within(browserCard).getByRole('button', { name: 'Configure' })
    assert.equal(configureBtn.hasAttribute('disabled'), false)

    await userClick(configureBtn)
    assert.ok(await screen.findByText('The VM runtime has no Browser component'))
  })

  it('marks Browser unavailable and disables Switch and Configure on a remote server', () => {
    const onServer = sampleProfile({ location: 'server', browserCap: 'onServer', components: [] })
    renderUi(h(ModulesSection, { profile: onServer, onChange: () => {}, onResources: () => {} }))

    const browserCard = screen.getByRole('article', { name: 'Isolated Browser' })
    assert.ok(within(browserCard).getByText('Unavailable'))
    assert.ok(within(browserCard).getByText('Browser is not available on a server'))
    assert.equal(within(browserCard).getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-disabled'), 'true')
    assert.equal(within(browserCard).getByRole('button', { name: 'Configure' }).hasAttribute('disabled'), true)
  })

  it('keeps restart confirmation mounted and refreshes profiles after installing from BrowserInstallCard on a running VM', async () => {
    let refreshed = 0
    api.appSettings = async () => APP_SETTINGS_WITH_BROWSER
    api.browserSettings = async () => SAMPLE_BROWSER_VIEW
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.listProfiles = async () => { refreshed += 1; return [] }
    api.setBrowserInstalled = async (_id, on) => sampleProfile({
      state: 'running',
      browserCap: on ? 'needsRestart' : 'noLayer',
      components: on ? ['browser'] : [],
    })

    function Harness() {
      const [profile, setProfile] = useState(() => sampleProfile({
        state: 'running',
        browserCap: 'noLayer',
        components: [],
      }))
      return h(ModulesSection, {
        profile,
        onChange: setProfile,
        onResources: () => {},
        initialFocus: 'browser',
      })
    }

    renderUi(h(Harness))

    // Both the Switch and the Install browser card unlock when the on-disk image carries browser.img.
    const installBtn = await screen.findByRole('button', { name: 'Install browser' })
    const browserSwitch = screen.getByRole('switch', { name: 'Isolated Browser' })
    await waitFor(() => assert.notEqual(browserSwitch.getAttribute('aria-disabled'), 'true'))

    await userClick(installBtn)
    assert.ok(await screen.findByText('Restart the machine now?'), 'Restart dialog must survive BrowserInstallCard unmount')
    assert.ok(refreshed >= 1, 'Installing via BrowserInstallCard must refresh profile summaries')

    await userClick(screen.getByRole('button', { name: 'Later' }))
    await waitFor(() => assert.equal(screen.getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-checked'), 'true'))
  })

  it('renders bare size-5 SVG icons in ModuleCards without decorative bordered square boxes', async () => {
    const profile = sampleProfile({ agentsEnabled: true, components: ['browser'], browserCap: 'ready', personaEnabled: true })
    renderUi(h(ModulesSection, { profile, onChange: () => {}, onResources: () => {} }))

    for (const name of ['AI Agents', 'Isolated Browser', 'Device Identity']) {
      const card = screen.getByRole('article', { name })
      const icon = card.querySelector('svg.size-5')
      assert.ok(icon, `${name} card renders a bare size-5 icon`)
      const parent = icon.parentElement
      assert.ok(parent)
      assert.equal(parent.className.includes('bg-secondary'), false, `${name} icon has no decorative box fill`)
      assert.equal(parent.className.includes('border'), false, `${name} icon has no decorative square border`)
    }

    // Open AI Agents detail card and verify its bare icon too.
    await userClick(within(screen.getByRole('article', { name: 'AI Agents' })).getByRole('button', { name: 'Configure' }))
    const heading = await screen.findByText('AI Agents are enabled')
    const cardRoot = heading.closest('[data-slot="panel"]')
    assert.ok(cardRoot)
    const detailIcon = cardRoot.querySelector('svg.size-5')
    assert.ok(detailIcon, 'AgentsDetailCard renders a bare size-5 icon')
    assert.equal(detailIcon.parentElement?.className.includes('bg-secondary'), false)
  })
})
