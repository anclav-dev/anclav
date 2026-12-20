/* Tests for EditServerDialog, ServerSettings root calm tip & no Beta badge,
   AddServerDialog post-add inline edit, and NewProfileDialog always-visible
   LocationField with Add server flow. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { pickOption, restoreNewProfileApi, setupNewProfileDefaults } from './new-profile-fixtures.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { AddServerDialog } from '../src/features/settings/components/AddServerDialog.tsx'
import { EditServerDialog } from '../src/features/settings/components/EditServerDialog.tsx'
import { IntegrationsSection } from '../src/features/settings/components/IntegrationsSection.tsx'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'
import { api, type ServerView, type UpdateServer } from '../src/shared/api.ts'
import { clearSpotlight, peekSpotlight } from '../src/shared/lib/spotlight.ts'
import { readStored, removeStored, STORAGE_KEYS, writeStored } from '../src/shared/storage.ts'

const saved = {
  listServers: api.listServers,
  discoverSshServers: api.discoverSshServers,
  ownKeys: api.ownKeys,
  addServer: api.addServer,
  updateServer: api.updateServer,
  checkServer: api.checkServer,
  serverRestarts: api.serverRestarts,
  onServerRestarts: api.onServerRestarts,
  onServerInstall: api.onServerInstall,
  nativeHostStatus: api.nativeHostStatus,
}

afterEach(() => {
  Object.assign(api, saved)
  restoreNewProfileApi()
  clearSpotlight()
  removeStored(STORAGE_KEYS.labsRemoteServers)
  window.location.hash = ''
})

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: 'srv-root-1',
    name: 'vps-eu',
    host: '203.0.113.20',
    port: 22,
    user: 'root',
    isRoot: true,
    profiles: ['Alpha'],
    supportsMicroVm: false,
    supportsDirectHost: true,
    ownKey: 'id_ed25519',
    publicKey: null,
    route: { kind: 'system', hasPassword: false },
    autoStart: true,
    health: {
      state: 'checked',
      hop: null,
      reason: null,
      facts: {
        os: 'Linux',
        machine: 'x86_64',
        kernel: '6.12.48',
        supportsCpuIdentity: false,
        kvm: 'missing',
        freeGib: 80,
        systemdUser: true,
        gocryptfs: false,
        swap: false,
        part: '0.2.2',
      },
      problems: ['noKvm'],
    },
    usable: true,
    installable: true,
    ...overrides,
  }
}

describe('Remote Servers: no Beta badge, calm root tip, and Edit server flow', () => {
  it('locks host/port/user & Create anclav user when profiles exist, keeps Name/Key editable, and refreshes discovered servers on save', async () => {
    const server = makeServer()
    const updates: Array<{ id: string; payload: UpdateServer }> = []
    let discoverCalls = 0
    api.listServers = async () => [server]
    api.discoverSshServers = async () => { discoverCalls += 1; return [] }
    api.ownKeys = async () => ['id_ed25519', 'work_ed25519']
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.checkServer = async id => (await api.listServers()).find(s => s.id === id) ?? makeServer()
    api.updateServer = async (id, payload) => {
      updates.push({ id, payload })
      return makeServer({ id, name: payload.name || payload.host })
    }

    renderUi(h(ServerSettings))
    const rowBtn = await screen.findByRole('button', { name: 'vps-eu' })
    assert.equal(screen.queryByText('Beta'), null)

    await userClick(rowBtn)
    // Root onboarding is under the server's quiet «More».
    await userClick(await screen.findByRole('button', { name: /System, fixes/ }))
    await waitFor(() => assert.ok(screen.getByText('Connected as root')))
    assert.ok(screen.getByText('Machines can run as root, or you can create a dedicated non-root anclav user without sudo.'))
    assert.equal((screen.getByRole('button', { name: 'Create anclav user' }) as HTMLButtonElement).disabled, true)
    assert.ok(screen.getByText('Delete the profiles on this server before changing its address or login.'))

    // Edit server is enabled even when Remove server is disabled due to hosted profiles.
    const editBtn = screen.getByRole('button', { name: 'Edit server' }) as HTMLButtonElement
    assert.equal(editBtn.disabled, false)
    assert.equal((screen.getByRole('button', { name: 'Remove server' }) as HTMLButtonElement).disabled, true)

    await userClick(editBtn)
    await waitFor(() => assert.ok(screen.getByText('Changing host, port, user, or key resets the connection check.')))

    // Host, user, and port are locked while Name & Key remain editable.
    assert.equal((screen.getByPlaceholderText('box.example.net') as HTMLInputElement).disabled, true)
    assert.equal((screen.getByPlaceholderText('deploy') as HTMLInputElement).disabled, true)
    assert.equal((screen.getByDisplayValue('22') as HTMLInputElement).disabled, true)

    const nameInput = screen.getByPlaceholderText('Optional label') as HTMLInputElement
    assert.equal(nameInput.disabled, false)
    fireEvent.change(nameInput, { target: { value: 'vps-prod' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.equal(updates.length, 1))
    assert.deepEqual(updates[0], {
      id: 'srv-root-1',
      payload: {
        name: 'vps-prod',
        host: '203.0.113.20',
        port: 22,
        user: 'root',
        key: { kind: 'keep' },
      },
    })
    await waitFor(() => assert.equal(discoverCalls, 2))
  })

  it('allows editing host, port, user, and SSH key when server has no profiles', async () => {
    const server = makeServer({ profiles: [], ownKey: 'id_ed25519' })
    const updates: UpdateServer[] = []
    api.ownKeys = async () => ['id_ed25519', 'work_ed25519']
    api.updateServer = async (_id, payload) => {
      updates.push(payload)
      return makeServer({ profiles: [], host: payload.host, port: payload.port, ownKey: null, publicKey: 'ssh-ed25519 AAAAnew' })
    }

    let open = true
    renderUi(h(EditServerDialog, {
      server,
      open,
      onOpenChange: next => { open = next },
      onSaved: () => {},
    }))

    await waitFor(() => assert.ok(screen.getByRole('combobox', { name: 'Key' })))
    const hostInput = screen.getByPlaceholderText('box.example.net') as HTMLInputElement
    assert.equal(hostInput.disabled, false)
    fireEvent.change(hostInput, { target: { value: '198.51.100.99' } })
    fireEvent.change(screen.getByDisplayValue('22'), { target: { value: '2222' } })
    await pickOption('Key', 'New key in Secret Service')
    await userClick(screen.getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.equal(updates.length, 1))
    assert.equal(updates[0].host, '198.51.100.99')
    assert.equal(updates[0].port, 2222)
    assert.deepEqual(updates[0].key, { kind: 'generate' })
    assert.equal(open, false)
  })

  it('lets the user edit a just-added server inline inside AddServerDialog', async () => {
    api.ownKeys = async () => []
    api.addServer = async input => makeServer({
      id: 'new-1',
      name: input.name || input.host,
      host: input.host,
      port: input.port,
      user: input.user,
      isRoot: input.user === 'root',
      ownKey: null,
      publicKey: 'ssh-ed25519 AAAAinitial',
      health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
      usable: false,
      installable: false,
    })
    const updates: UpdateServer[] = []
    api.updateServer = async (_id, payload) => {
      updates.push(payload)
      return makeServer({
        id: 'new-1',
        name: payload.name || payload.host,
        host: payload.host,
        port: payload.port,
        user: payload.user,
        isRoot: false,
        ownKey: null,
        publicKey: 'ssh-ed25519 AAAAinitial',
        health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
        usable: false,
        installable: false,
      })
    }

    const received: ServerView[] = []
    renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: s => { received.push(s) } }))

    fireEvent.change(screen.getByPlaceholderText('box.example.net'), { target: { value: '203.0.113.5' } })
    fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'root' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    await waitFor(() => assert.ok(screen.getByText('Machines can run as root, or you can create a dedicated non-root anclav user without sudo.')))
    await userClick(screen.getByRole('button', { name: 'Edit' }))

    fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'deploy' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.equal(updates.length, 1))
    assert.equal(updates[0].user, 'deploy')
    assert.equal(received.at(-1)?.user, 'deploy')
  })

  it('omits Beta badge from IntegrationsSection Remote Servers row and covers KVM + Direct VPS', async () => {
    api.listServers = async () => []
    api.nativeHostStatus = async () => ({
      cliReady: true,
      wrapperInstalled: false,
      extensionAvailable: true,
      extensionDisplayPath: '/app/extension',
      defaultFirefoxId: 'transfer@anclav.dev',
      allowedIds: [],
      browsers: [],
    })
    renderUi(h(IntegrationsSection, { value: null, error: null, onRetry: () => {}, onChange: () => {} }))
    assert.ok(await screen.findByText('Run profiles around the clock on remote Linux KVM servers or standard Linux VPS (Direct VPS mode).'))
    assert.equal(screen.queryByText('Beta'), null)
  })
})

describe('NewProfileDialog always-visible LocationField', () => {
  it('shows Location even with 0 servers and routes Add server to Integrations → Servers', async () => {
    setupNewProfileDefaults()
    api.listServers = async () => []

    let closed = 0
    await act(async () => {
      renderUi(h(NewProfileDialog, {
        open: true,
        onOpenChange: open => { if (!open) closed += 1 },
        onCreated: () => {},
      }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    assert.ok(screen.getByRole('combobox', { name: 'Location' }))

    await pickOption('Location', 'Server')
    const serverCombo = await screen.findByRole('combobox', { name: 'Server' })
    assert.ok(serverCombo.textContent?.includes('No ready servers yet'))
    assert.equal((screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement).disabled, true)

    await pickOption('Server', 'Add server…')
    assert.equal(closed, 1)
    assert.equal(readStored(STORAGE_KEYS.labsRemoteServers), '1')
    assert.equal(peekSpotlight(), 'settings:servers')
    assert.equal(window.location.hash, '#settings/integrations')
  })

  it('avoids flashing No ready servers yet while listServers is pending and respects labsRemoteServers=0', async () => {
    setupNewProfileDefaults()
    let resolveServers: (list: ServerView[]) => void = () => {}
    api.listServers = () => new Promise<ServerView[]>(r => { resolveServers = r })
    api.appSettings = async () => ({
      image: null,
      oldImages: { count: 0, bytes: 0, removeOnImport: true },
      idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
      updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
      ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
      privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
      about: { version: '0.1.0', build: 'test' },
    })
    writeStored(STORAGE_KEYS.labsRemoteServers, '0')

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    // While listServers is pending, picking Server shows a skeleton and does NOT flash No ready servers yet.
    await pickOption('Location', 'Server')
    assert.equal(screen.queryByText('No ready servers yet'), null)

    // Switch back to This computer and resolve servers with a usable server: labsRemoteServers=0 prevents auto-switch.
    await pickOption('Location', 'This computer')
    await act(async () => { resolveServers([makeServer({ id: 'srv-ready', profiles: [], usable: true })]) })
    assert.equal(screen.getByRole('combobox', { name: 'Location' }).textContent?.includes('This computer'), true)
  })

  it('prefers an available server over a full Direct VPS, keeps presets & disabled Encrypt visible, and offers Add server… in dropdown', async () => {
    setupNewProfileDefaults()
    const fullDirect = makeServer({
      id: 'srv-full-direct',
      name: 'hetzner-full',
      profiles: ['Existing'],
      hasDirectProfile: true,
      supportsMicroVm: false,
      supportsDirectHost: true,
      usable: true,
    })
    const freeDirect = makeServer({
      id: 'srv-free-direct',
      name: 'do-free',
      profiles: [],
      hasDirectProfile: false,
      supportsMicroVm: false,
      supportsDirectHost: true,
      usable: true,
    })
    api.listServers = async () => [fullDirect, freeDirect]

    let closed = 0
    await act(async () => {
      renderUi(h(NewProfileDialog, {
        open: true,
        onOpenChange: open => { if (!open) closed += 1 },
        onCreated: () => {},
      }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Location', 'Server')
    // Defaults to the available Direct VPS instead of the full one.
    assert.ok(screen.getByRole('combobox', { name: 'Server' }).textContent?.includes('do-free'))
    // No separate '+' Add server button next to the dropdown.
    assert.equal(screen.queryByRole('button', { name: 'Add server' }), null)
    // Presets remain visible in Direct VPS mode!
    assert.ok(screen.getByRole('button', { name: 'AI Agent' }))
    assert.ok(screen.getByRole('button', { name: 'Private Browser' }))
    assert.ok(screen.getByRole('button', { name: 'Clean Linux' }))
    // Encrypt environment stays visible & disabled with clear reason.
    const encSwitch = screen.getByRole('switch', { name: 'Encrypt environment' })
    assert.equal(encSwitch.getAttribute('aria-disabled'), 'true')
    assert.equal(encSwitch.getAttribute('aria-checked'), 'false')
    assert.ok(screen.getByText('Requires KVM microVM (unavailable in Direct VPS mode).'))

    // Selecting Add server… inside the Server dropdown opens Settings → Integrations → Servers.
    await pickOption('Server', 'Add server…')
    assert.equal(closed, 1)
    assert.equal(peekSpotlight(), 'settings:servers')
    assert.equal(window.location.hash, '#settings/integrations')
  })
})
