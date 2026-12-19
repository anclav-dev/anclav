/* Wave 1 Track 6 regression tests (Audits 3, 5, 6 — Profile & Settings):
   - MoveSecretsDialog loadError vs moveError + working Retry on non-CoreError
   - BrowserSection browserRestart + load-error Retry
   - BrowserLoginsCard profile-switch isolation + error Retry
   - DeviceSection / VaultSection / SnapshotsSection / JournalSection error + Retry
   - ExitSection / EntryHopSection / EntryDefaultSection optimistic rollback on failure
   - ControlHubModules VaultModuleRow live refresh + error fallback
   - NewProfileDialog close guard while creating + drawDevice failure Retry
   - ProfileHeader UpdateNote suppression + exitAlert wrapper + LocalImageOfferBanner failed/Cancel
   - VaultEntryDialog / ReviewDialog / SaveToComputerDialog close guard while busy
   - ExitSection + PasteWireGuardButton deferred clear/close on running machine
   - TelemetryRow store pub/sub sync */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor, within } from './render.ts'
import { restoreNewProfileApi, setupNewProfileDefaults } from './new-profile-fixtures.ts'
import { BrowserLoginsCard } from '../src/features/profile/BrowserLoginsCard.tsx'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { DeviceSection } from '../src/features/profile/DeviceSection.tsx'
import { EntryHopSection } from '../src/features/profile/EntryHopSection.tsx'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { JournalSection } from '../src/features/profile/JournalSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { LocalImageOfferBanner } from '../src/features/profile/ProfileUpdateBanners.tsx'
import { ReviewDialog } from '../src/features/profile/ReviewDialog.tsx'
import { SnapshotsSection } from '../src/features/profile/SnapshotsSection.tsx'
import { VaultEntryDialog } from '../src/features/profile/VaultEntryDialog.tsx'
import { VaultSection } from '../src/features/profile/VaultSection.tsx'
import { notifyVaultChanged } from '../src/features/profile/vault-events.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { EntryDefaultSection } from '../src/features/settings/components/EntryDefaultSection.tsx'
import { MoveSecretsDialog } from '../src/features/settings/components/MoveSecretsDialog.tsx'
import { TelemetryRow } from '../src/features/settings/components/TelemetryRow.tsx'
import {
  api, type BrowserLoginsView, type BrowserSettingsView, type ProfileDetail, type SecretStoreView,
  type TelemetryView,
} from '../src/shared/api.ts'
import { resetImageUpdateStoreForTest } from '../src/shared/image-update-store.ts'
import { publishTelemetryState } from '../src/shared/telemetry-store.ts'

const savedApi = { ...api }

afterEach(() => {
  Object.assign(api, savedApi)
  restoreNewProfileApi()
  resetImageUpdateStoreForTest()
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'p1', name: 'Work', state: 'running', exit: 'system',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0,
    browserCap: 'ready', personaEnabled: true, agentsEnabled: true, vaultEnabled: true,
    location: 'local', runtimeMode: 'micro_vm', sshAlias: 'anclav-p1', sshConfigEnabled: false,
    encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    exitView: { kind: 'system', hasPassword: false }, exitPin: { mode: 'off' },
    components: ['browser'], stale: false, exitChanged: false, outdated: false,
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    device: {
      hostname: 'debian-1', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03', machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk1',
    },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
    ...overrides,
  }
}

const SAMPLE_BROWSER_VIEW: BrowserSettingsView = {
  settings: {
    width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
    auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
    webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
    dnt: false, start_pages: [], restore_session: true, theme: 'dark', ublock_enabled: false, addons: [],
    agent_control: false,
  },
  resolved: {
    languages: ['en-US', 'en'], timezone: 'UTC', cores: 4, fonts: 80, mics: 1, cams: 0, speakers: 1,
    webgl: null, voices: 0, webrtcIp: null, geoLat: null, geoLon: null,
  },
  findings: [], stale: true, machineRunning: true,
  choices: { screens: [[1920, 1080]], fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
  fonts: null,
}

async function pickCombo(label: string, optionName: string) {
  const trigger = await screen.findByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

describe('Wave 1 Track 6 — Profile & Settings P0/P1 fixes', () => {
  it('MoveSecretsDialog shows load error + enabled Retry on plain Error rejection and recovers', async () => {
    let calls = 0
    api.secretsToMove = async () => {
      calls += 1
      if (calls === 1) throw new Error('store temporarily unreachable')
      return [{ key: 'p1', name: 'Work', server: false }]
    }
    api.onSecretsMove = () => () => {}
    const view: SecretStoreView = {
      chosen: { kind: 'keychain', onepasswordVault: 'Anclav', bitwardenFolder: 'Anclav', bitwardenCollection: null },
      stores: [
        { kind: 'keychain', version: null, state: 'ready' },
        { kind: '1password', version: '2.30.0', state: 'ready' },
      ],
    }

    renderUi(h(MoveSecretsDialog, { to: '1password', view, onClose: () => {}, onMoved: () => {} }))
    assert.ok(await screen.findByText(/store temporarily unreachable/))
    const retryBtn = screen.getByRole('button', { name: 'Retry' }) as HTMLButtonElement
    assert.equal(retryBtn.disabled, false)

    await userClick(retryBtn)
    assert.ok(await screen.findByText('Work'))
    assert.equal(calls, 2)
  })

  it('BrowserSection uses api.browserRestart and offers Retry on load error', async () => {
    let loadCalls = 0
    const restarted: string[] = []
    let closed = 0
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.browserSettings = async () => {
      loadCalls += 1
      if (loadCalls === 1) throw new Error('browser settings offline')
      return SAMPLE_BROWSER_VIEW
    }
    api.browserRestart = async id => { restarted.push(id) }
    api.browserClose = async () => { closed += 1 }

    renderUi(h(BrowserSection, { profile: sampleProfile(), onChange: () => {} }))
    assert.ok(await screen.findByText('browser settings offline'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    await userClick(await screen.findByRole('button', { name: 'Restart browser' }))
    await waitFor(() => assert.deepEqual(restarted, ['p1']))
    assert.equal(closed, 0)
  })

  it('BrowserLoginsCard isolates profile switches mid-request and shows error + Retry', async () => {
    let resolveA!: (v: BrowserLoginsView) => void
    let failB!: (e: unknown) => void
    let bCalls = 0
    api.listBrowserLogins = id => {
      if (id === 'A') return new Promise<BrowserLoginsView>(r => { resolveA = r })
      bCalls += 1
      if (bCalls === 1) return new Promise<BrowserLoginsView>((_r, rej) => { failB = rej })
      return Promise.resolve({ status: 'ready', logins: [] })
    }

    const ui = renderUi(h(BrowserLoginsCard, {
      profileId: 'A', machineRunning: true, onSavedToVault: () => {}, onImportedAll: () => {},
    }))
    ui.rerender(h(BrowserLoginsCard, {
      profileId: 'B', machineRunning: true, onSavedToVault: () => {}, onImportedAll: () => {},
    }))

    // Profile A resolves late: must never leak into Profile B.
    await act(async () => {
      resolveA({
        status: 'ready',
        logins: [{ id: 'l1', hostname: 'https://secret-a.example', username: 'alice', timePasswordChanged: 1 }],
      })
    })
    assert.equal(screen.queryByText('secret-a.example'), null)

    // Profile B fails: must show error + Retry (not infinite skeleton), and recover on Retry.
    await act(async () => { failB(new Error('login db locked')) })
    assert.ok(await screen.findByText('login db locked'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.ok(await screen.findByText('No saved logins found in the browser.'))
  })

  it('DeviceSection, VaultSection, SnapshotsSection, and JournalSection render error + Retry', async () => {
    api.cpuModels = async () => { throw new Error('cpu list down') }
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    const devUi = renderUi(h(DeviceSection, { profile: sampleProfile(), onChange: () => {}, onResources: () => {} }))
    assert.ok(await screen.findByText('cpu list down'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    devUi.unmount()

    api.listVaultEntries = async () => { throw new Error('vault locked') }
    api.secretStore = async () => ({
      chosen: { kind: 'keychain', onepasswordVault: 'Anclav', bitwardenFolder: 'Anclav', bitwardenCollection: null },
      stores: [{ kind: 'keychain', version: null, state: 'ready' }],
    })
    const vaultUi = renderUi(h(VaultSection, { profile: sampleProfile({ components: [] }) }))
    assert.ok(await screen.findByText('vault locked'))
    assert.equal(screen.queryByText('Vault is empty'), null)
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    vaultUi.unmount()

    api.listSnapshots = async () => { throw new Error('apfs scan failed') }
    const snapUi = renderUi(h(SnapshotsSection, { profile: sampleProfile({ state: 'stopped' }), onChange: () => {} }))
    assert.ok(await screen.findByText('apfs scan failed'))
    assert.equal(screen.queryByText(/No snapshots yet/), null)
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    snapUi.unmount()

    api.journalRows = async () => { throw new Error('journal unreadable') }
    const jUi = renderUi(h(JournalSection, { profileId: 'p1', running: false }))
    assert.ok(await screen.findByText('journal unreadable'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    jUi.unmount()
  })

  it('rolls back optimistic dropdown selections on failure in ExitSection, EntryHopSection, and EntryDefaultSection', async () => {
    api.listProxies = async () => []
    api.setExit = async () => { throw new Error('exit rejected') }
    const exitUi = renderUi(h(ExitSection, { profile: sampleProfile({ state: 'stopped' }), onChange: () => {} }))
    await pickCombo('Exit', 'Offline')
    assert.ok(await screen.findByText('exit rejected'))
    assert.equal(screen.getByRole('combobox', { name: 'Exit' }).textContent?.includes('Offline'), false)
    exitUi.unmount()

    api.getProfileEntry = async () => ({ mode: 'inherit', effective: { kind: 'off', hasPassword: false } })
    api.setProfileEntry = async () => { throw new Error('entry rejected') }
    const hopUi = renderUi(h(EntryHopSection, { profile: sampleProfile({ exit: 'socks5' }) }))
    await pickCombo('Entry hop', 'Off')
    assert.ok(await screen.findByText('entry rejected'))
    assert.ok(screen.getByRole('combobox', { name: 'Entry hop' }).textContent?.includes('Inherit default'))
    hopUi.unmount()

    api.getDefaultEntry = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false })
    api.setDefaultEntry = async () => { throw new Error('default rejected') }
    const defUi = renderUi(h(EntryDefaultSection))
    await pickCombo('Hide connection to proxy by default', 'Off')
    assert.ok(await screen.findByText('default rejected'))
    assert.ok(screen.getByRole('combobox', { name: 'Hide connection to proxy by default' }).textContent?.includes('Proxy'))
    defUi.unmount()
  })

  it('VaultModuleRow keeps Enabled on fetch error and refreshes on notifyVaultChanged', async () => {
    let calls = 0
    api.listVaultEntries = async () => {
      calls += 1
      if (calls === 1) throw new Error('keychain busy')
      return [{ id: '1', label: 'GitHub', username: 'u', url: null, hasSecret: true, hasTotp: true, hasNotes: false, updatedAtUnix: 1 }]
    }
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })

    renderUi(h(ControlHubModules, {
      profile: sampleProfile({ agentsEnabled: false, components: [], personaEnabled: false, vaultEnabled: true }),
      running: false,
      onOpen: () => {},
    }))
    await waitFor(() => assert.equal(calls, 1))
    assert.ok(screen.getByText('Enabled'))
    assert.equal(screen.queryByText('No saved items'), null)

    await act(async () => { notifyVaultChanged('p1') })
    assert.ok(await screen.findByText('1 item · 1 2FA'))
  })

  it('NewProfileDialog shows Retry on drawDevice failure and blocks close while creating', async () => {
    setupNewProfileDefaults()
    let drawCalls = 0
    const prevDraw = api.drawDevice
    api.drawDevice = async () => {
      drawCalls += 1
      if (drawCalls === 1) throw new Error('draw failed')
      return prevDraw()
    }
    let resolveCreate!: () => void
    api.createProfile = () => new Promise(resolve => {
      resolveCreate = () => resolve({
        id: 'new-1', name: 'New', state: 'stopped', exit: 'none', projects: 0, browserCap: 'notInstalled',
        hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      })
    })

    let closeAttempts = 0
    renderUi(h(NewProfileDialog, {
      open: true,
      onOpenChange: next => { if (!next) closeAttempts += 1 },
      onCreated: () => {},
    }))
    assert.ok(await screen.findByText('draw failed'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await userClick(screen.getByRole('button', { name: 'Create' }))
    const cancelBtn = screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement
    assert.equal(cancelBtn.disabled, true)
    assert.equal(closeAttempts, 0)
    await act(async () => { resolveCreate() })
    await waitFor(() => assert.equal(closeAttempts, 1))
  })

  it('ProfileHeader suppresses UpdateNote during local image offer, hides empty ExitStatusNote wrapper, and LocalImageOfferBanner surfaces failed errors + hides Cancel during check', async () => {
    resetImageUpdateStoreForTest({ phase: 'failed', imageId: 'img-2', bytes: 100, error: new Error('sha256 mismatch') })
    const p = sampleProfile({ outdated: true, location: 'local' })
    const headerUi = renderUi(h(ProfileHeader, { profile: p }))
    assert.equal(screen.queryByText('Started by an older version of anclav.'), null)
    assert.ok(screen.getByText('sha256 mismatch'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    // Healthy running profile must not render an empty ExitStatusNote wrapper div.
    assert.equal(headerUi.container.querySelectorAll('[data-profile-alerts] .animate-section-in').length, 1)
    headerUi.unmount()

    resetImageUpdateStoreForTest({ phase: 'downloading', imageId: 'img-2', bytes: 100, step: 'check', done: 100, total: 100 })
    renderUi(h(LocalImageOfferBanner, { profile: p }))
    assert.ok(screen.getByText('Verifying image…'))
    assert.equal(screen.queryByRole('button', { name: 'Cancel' }), null)
  })

  it('VaultEntryDialog and ReviewDialog disable Cancel while saving/accepting', async () => {
    let resolveAdd!: () => void
    api.addVaultEntry = () => new Promise(resolve => {
      resolveAdd = () => resolve({
        id: 'v1', label: 'My Key', username: '', url: null, hasSecret: true, hasTotp: false, hasNotes: false, updatedAtUnix: 1,
      })
    })
    let vaultClosed = 0
    const vUi = renderUi(h(VaultEntryDialog, {
      open: true, profileId: 'p1', editing: null,
      onOpenChange: next => { if (!next) vaultClosed += 1 },
      onSaved: () => {},
    }))
    fireEvent.change(screen.getByPlaceholderText('Site or service name'), { target: { value: 'My Key' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))
    assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, true)
    await act(async () => { resolveAdd() })
    await waitFor(() => assert.equal(vaultClosed, 1))
    vUi.unmount()

    let resolveAccept!: () => void
    api.projectReview = async () => ({ path: '.mcp.json', hash: 'h1', size: 2, diff: '--- a\n+++ b\n+{}\n' })
    api.projectAccept = () => new Promise(resolve => { resolveAccept = resolve })
    let reviewClosed = 0
    renderUi(h(ReviewDialog, { profileId: 'p1', target: { project: 'app', path: '.mcp.json' }, onClose: () => { reviewClosed += 1 } }))
    const acceptBtn = await screen.findByRole('button', { name: 'Accept' })
    await waitFor(() => assert.equal((acceptBtn as HTMLButtonElement).disabled, false))
    await userClick(acceptBtn)
    assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, true)
    await act(async () => { resolveAccept() })
    await waitFor(() => assert.equal(reviewClosed, 1))
  })

  it('ExitSection defers clearing PasteWireGuardButton on a running machine until restart + save resolve', async () => {
    const wgConf = '[Interface]\nPrivateKey = AAAA\nAddress = 10.0.0.2/32\n\n[Peer]\nPublicKey = BBBB\nEndpoint = 1.2.3.4:51820'
    api.clipboardText = async () => ''
    let setCalls = 0
    api.setWireguardExitText = async () => {
      setCalls += 1
      if (setCalls === 1) throw new Error('bad wg key')
      return sampleProfile({ exit: 'wireguard', exitView: { kind: 'wireguard', hasPassword: false, endpoint: '1.2.3.4:51820' } })
    }

    renderUi(h(ExitSection, {
      profile: sampleProfile({ state: 'running', exit: 'wireguard', exitView: { kind: 'wireguard', hasPassword: false } }),
      onChange: () => {},
      onRestart: () => {},
    }))
    await userClick(screen.getByRole('button', { name: 'Paste .conf' }))
    const box = await screen.findByLabelText('WireGuard configuration text') as HTMLTextAreaElement
    fireEvent.change(box, { target: { value: wgConf } })
    await userClick(screen.getByRole('button', { name: 'Apply' }))

    // Cancel restart: dialog stays open and draft is preserved.
    const alertDialog = await screen.findByRole('alertdialog')
    await userClick(within(alertDialog).getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByRole('alertdialog'), null))
    assert.equal(box.value, wgConf)
    assert.equal(setCalls, 0)

    // Confirm restart, API rejects: dialog stays open with error and draft preserved.
    await userClick(screen.getByRole('button', { name: 'Apply' }))
    await userClick(await screen.findByRole('button', { name: 'Restart' }))
    assert.ok((await screen.findAllByText('bad wg key')).length >= 1)
    assert.equal(box.value, wgConf)

    // Retry and succeed: dialog closes cleanly.
    await userClick(screen.getByRole('button', { name: 'Apply' }))
    await userClick(await screen.findByRole('button', { name: 'Restart' }))
    await waitFor(() => assert.equal(screen.queryByLabelText('WireGuard configuration text'), null))
  })

  it('TelemetryRow stays in sync with publishTelemetryState', async () => {
    const viewOff: TelemetryView = {
      enabled: false, asked: false, envDisabled: false, installId: null,
      endpoint: 'https://telemetry.anclav.sh/v1/ping', previewJson: '{}',
    }
    api.telemetryState = async () => viewOff
    renderUi(h(TelemetryRow))
    const sw = await screen.findByRole('switch', { name: 'Anonymous usage statistics' })
    assert.equal(sw.getAttribute('aria-checked'), 'false')
    await act(async () => { publishTelemetryState({ ...viewOff, enabled: true, asked: true, installId: 'id-1' }) })
    await waitFor(() => assert.equal(sw.getAttribute('aria-checked'), 'true'))
  })
})
