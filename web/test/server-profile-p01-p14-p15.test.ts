/* Unit tests for Track A (P0.1.4, P1.4, P1.5): sidebar server mark,
   profile-level outdated server-part & local image banners, and live remote
   connection progress steps. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'
import { ServerPartUpdateBanner } from '../src/features/profile/ProfileUpdateBanners.tsx'
import { RemoteConnectLoadingPanel, RemoteStartingBanner } from '../src/features/profile/RemoteConnectStatus.tsx'
import { useRemoteOpenProgress } from '../src/features/profile/remote-connect-hooks.ts'
import { SidebarProfileRow } from '../src/features/profiles/SidebarProfileRow.tsx'
import { api, type ProfileConnectStep, type ProfileDetail, type ProfileSummary, type ServerView } from '../src/shared/api.ts'
import { resetImageUpdateStoreForTest } from '../src/shared/image-update-store.ts'
import { profileSummary, refreshProfiles } from '../src/shared/profiles-store.ts'

const saved = {
  installServer: api.installServer,
  restartMachine: api.restartMachine,
  getProfile: api.getProfile,
  listProfiles: api.listProfiles,
  onServerInstall: api.onServerInstall,
  onProfileConnectStep: api.onProfileConnectStep,
}

afterEach(() => {
  Object.assign(api, saved)
  resetImageUpdateStoreForTest()
})

const noop = () => {}

function sampleDetail(over: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'p-remote',
    name: 'Hetzner VPS',
    state: 'running',
    exit: 'system',
    hardware: { cpu: 'x86_64', cores: 4, memoryMib: 8192 },
    projects: 0,
    browserCap: 'ready',
    location: 'server',
    runtimeMode: 'direct_host',
    serverName: 'hetzner-vps',
    serverId: 'srv-hz',
    serverPartInstalled: '0.3.8',
    serverPartUpdate: '0.3.9',
    serverInstallable: true,
    encrypted: false,
    components: ['browser'],
    device: {
      hostname: 'vps-1', user: 'agent', cpu: 'x86_64', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:00:00:01', machineId: 'a'.repeat(32), diskSerial: 'b'.repeat(20),
    },
    resources: { cores: 4, memoryMib: 8192, diskMib: 80 * 1024 },
    exitView: { kind: 'system', hasPassword: false },
    exitPin: { mode: 'off' },
    sshAlias: 'anclav-p-remote',
    sshConfigEnabled: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 100 * 1024, maxDiskMib: 512 * 1024,
    },
    ...over,
  }
}

describe('Sidebar server mark (P1.5)', () => {
  const rowActions = {
    pinned: new Set<string>(),
    folders: [],
    onTogglePin: noop,
    onRenameProfile: noop,
    onEditAppearance: noop,
    onCreateFolder: noop,
    onDeleteProfile: noop,
    onEditFolder: noop,
    onDeleteFolder: noop,
  }

  it('shows server icon mark for remote profiles and omits it for local profiles', () => {
    const localSummary: ProfileSummary = {
      id: 'loc-1', name: 'Local', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0, browserCap: 'notInstalled', location: 'local', encrypted: false,
    }
    const localView = renderUi(h(SidebarProfileRow, {
      profile: localSummary, selected: false, actions: rowActions, onSelect: noop,
    }))
    assert.equal(localView.container.querySelector('[data-sidebar-server-mark]'), null)
    localView.unmount()

    const remoteSummary: ProfileSummary = { ...localSummary, id: 'rem-1', name: 'Remote', location: 'server', runtimeMode: 'direct_host' }
    const remoteView = renderUi(h(SidebarProfileRow, {
      profile: remoteSummary, selected: false, actions: rowActions, onSelect: noop,
    }))
    assert.ok(remoteView.container.querySelector('[data-sidebar-server-mark]'))
    remoteView.unmount()
  })
})

describe('Profile workspace outdated banners (P0.1.4)', () => {
  it('hides UpdateNote while serverPartUpdate is present, updates stopped profile directly, and confirms + auto-restarts running profile', async () => {
    const installs: string[] = []
    const restarts: string[] = []
    api.onServerInstall = () => noop
    api.restartMachine = async id => { restarts.push(id) }
    api.installServer = async id => {
      installs.push(id)
      return {
        id, name: 'hetzner-vps', host: '203.0.113.7', port: 22, user: 'agent', isRoot: false, profiles: ['Hetzner VPS'],
        ownKey: null, publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
        health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
        usable: true, installable: true, partUpdate: null,
      }
    }
    const updated: ProfileDetail[] = []
    api.getProfile = async () => sampleDetail({ serverPartUpdate: undefined, serverPartInstalled: '0.3.9' })

    // (a) UpdateNote is suppressed while serverPartUpdate banner is active, and (b) stopped profile updates directly without confirm modal.
    const stoppedView = renderUi(h(ProfileHeader, {
      profile: sampleDetail({ state: 'stopped', outdated: true }),
      alertsOnly: true,
      onChange: next => { updated.push(next) },
    }))
    assert.ok(stoppedView.container.querySelector('[data-server-part-update-banner]'))
    assert.ok(screen.getByText('Server part update available (0.3.9)'))
    assert.equal(screen.queryByText('Started by an older version of anclav.'), null, 'UpdateNote suppressed while serverPartUpdate is active')
    await userClick(screen.getByRole('button', { name: 'Update server' }))
    assert.equal(screen.queryByText('Update server part and restart machine?'), null, 'stopped profile updates directly without confirm modal')
    await waitFor(() => assert.deepEqual(installs, ['srv-hz']))
    await waitFor(() => assert.equal(updated.length, 1))
    assert.deepEqual(restarts, [], 'stopped profile must not auto-restart')
    stoppedView.unmount()

    // (c) Running profile opens confirm modal first, then installs and triggers auto-restart on confirm.
    const runningView = renderUi(h(ProfileHeader, {
      profile: sampleDetail({ state: 'running', outdated: true }),
      alertsOnly: true,
      onChange: next => { updated.push(next) },
    }))
    assert.equal(screen.queryByText('Started by an older version of anclav.'), null)
    await userClick(screen.getByRole('button', { name: 'Update server' }))
    assert.ok(await screen.findByText('Update server part and restart machine?'))
    assert.deepEqual(installs, ['srv-hz'], 'must wait for confirmation before starting install')
    await userClick(screen.getByRole('button', { name: 'Update & restart' }))
    await waitFor(() => assert.deepEqual(installs, ['srv-hz', 'srv-hz']))
    await waitFor(() => assert.deepEqual(restarts, ['p-remote']))
    await waitFor(() => assert.equal(updated.length, 2))
    runningView.unmount()
  })

  it('shows 1-click Update image banner for local profiles when a newer image offer exists', async () => {
    let started = 0
    resetImageUpdateStoreForTest(
      { phase: 'available', imageId: 'debian-13-20261218', bytes: 420_000_000 },
      { downloadFn: async () => { started += 1 }, onDownload: () => noop },
    )
    const local = sampleDetail({ id: 'loc-upd', location: 'local', runtimeMode: 'micro_vm', serverName: undefined, serverId: undefined, serverPartUpdate: undefined })
    const view = renderUi(h(ProfileHeader, { profile: local, alertsOnly: true }))
    assert.ok(view.container.querySelector('[data-image-update-banner]'))
    assert.ok(screen.getByText('A newer system image is available'))
    await userClick(screen.getByRole('button', { name: 'Update image' }))
    assert.equal(started, 1)
    view.unmount()
  })

  it('allows updating when serverInstallable is false and guards async completion across profile switch', async () => {
    let resolveInstall: (s: ServerView) => void = () => {}
    api.onServerInstall = () => noop
    api.installServer = () => new Promise<ServerView>(r => { resolveInstall = r })
    api.getProfile = async id => sampleDetail({ id, serverPartUpdate: undefined })

    const updatedIds: string[] = []
    const p1 = sampleDetail({ id: 'p-one', serverId: 'srv-1', serverInstallable: false, serverPartUpdate: '0.3.9' })
    const p2 = sampleDetail({ id: 'p-two', serverId: 'srv-2', serverInstallable: true, serverPartUpdate: '0.3.9' })

    const view = renderUi(h(ServerPartUpdateBanner, {
      profile: p1,
      onUpdated: next => { updatedIds.push(next.id) },
    }))
    const btn1 = screen.getByRole('button', { name: 'Update server' }) as HTMLButtonElement
    assert.equal(btn1.disabled, false, 'direct update allowed even when serverInstallable is false')
    await userClick(btn1)
    assert.equal((screen.getByRole('button', { name: /Updating…/ }) as HTMLButtonElement).disabled, true)

    // Switch to another profile while srv-1 install is still in flight: p2 must not look busy.
    view.rerender(h(ServerPartUpdateBanner, {
      profile: p2,
      onUpdated: next => { updatedIds.push(next.id) },
    }))
    assert.equal((screen.getByRole('button', { name: 'Update server' }) as HTMLButtonElement).disabled, false)

    await act(async () => {
      resolveInstall({
        id: 'srv-1', name: 'srv-1', host: '203.0.113.7', port: 22, user: 'agent', isRoot: false, profiles: [],
        ownKey: null, publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
        health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
        usable: true, installable: true, partUpdate: null,
      })
    })
    assert.deepEqual(updatedIds, [], 'stale install completion must never overwrite newly active profile')
    view.unmount()
  })
})

describe('Live remote connection progress steps (P1.4)', () => {
  it('honors the 1000ms anti-flicker delay even when connecting fires immediately and resets stale phase on retry', async () => {
    const listeners = new Set<(s: ProfileConnectStep) => void>()
    api.onProfileConnectStep = l => { listeners.add(l); return () => { listeners.delete(l) } }
    const emit = (step: ProfileConnectStep) => { for (const l of listeners) l(step) }

    function Probe({ id, active }: { id: string; active: boolean }) {
      const state = useRemoteOpenProgress(id, active)
      return h('pre', { 'data-testid': 'open-probe' }, JSON.stringify(state))
    }

    const view = renderUi(h(Probe, { id: 'p-fast', active: true }))
    act(() => emit({ profileId: 'p-fast', phase: 'connecting' }))
    assert.deepEqual(
      JSON.parse(screen.getByTestId('open-probe').textContent ?? ''),
      { showPanel: false, phase: 'connecting' },
      'connecting event before 1000ms must not flash the loading panel',
    )

    await waitFor(
      () => assert.deepEqual(
        JSON.parse(screen.getByTestId('open-probe').textContent ?? ''),
        { showPanel: true, phase: 'connecting' },
      ),
      { timeout: 2000 },
    )

    // Deactivate then re-activate (Retry): stale phase clears and 1000ms delay re-arms.
    view.rerender(h(Probe, { id: 'p-fast', active: false }))
    assert.deepEqual(JSON.parse(screen.getByTestId('open-probe').textContent ?? ''), { showPanel: false, phase: null })

    view.rerender(h(Probe, { id: 'p-fast', active: true }))
    assert.deepEqual(
      JSON.parse(screen.getByTestId('open-probe').textContent ?? ''),
      { showPanel: false, phase: null },
      're-activation must start clean with null phase and fresh 1000ms delay',
    )
    view.unmount()
  })

  it('renders real stage labels and hides raw IPs in loading panel & starting banner', async () => {
    const listeners = new Set<(s: ProfileConnectStep) => void>()
    api.onProfileConnectStep = l => { listeners.add(l); return () => { listeners.delete(l) } }
    const emit = (step: ProfileConnectStep) => { for (const l of listeners) l(step) }

    const panel = renderUi(h(RemoteConnectLoadingPanel, {
      profileName: 'Hetzner VPS', serverName: '203.0.113.7', phase: 'loading_status',
    }))
    assert.ok(panel.container.textContent?.includes('Loading profile state…'))
    assert.equal(panel.container.textContent?.includes('203.0.113.7'), false, 'loading panel never exposes raw IP')
    panel.unmount()

    const banner = renderUi(h(RemoteStartingBanner, { profileId: 'p-remote', active: true }))
    const bannerEl = banner.container.querySelector('[data-remote-connect-banner]') as HTMLElement | null
    assert.ok(bannerEl)
    assert.equal(bannerEl.getAttribute('data-variant'), 'default', 'SSH connect banner stays calm neutral (default), never info/orange')
    assert.equal(bannerEl.getAttribute('role'), 'status', 'SSH connect banner uses polite status role, not alert')
    assert.equal(bannerEl.getAttribute('aria-live'), 'polite')
    assert.ok(banner.container.textContent?.includes('Starting environment…'))
    act(() => emit({ profileId: 'p-remote', phase: 'connecting' }))
    assert.ok(banner.container.textContent?.includes('Connecting over SSH…'))
    act(() => emit({ profileId: 'p-remote', phase: 'checking_part' }))
    assert.ok(banner.container.textContent?.includes('Checking server part…'))
    act(() => emit({ profileId: 'p-remote', phase: 'starting' }))
    assert.ok(banner.container.textContent?.includes('Starting environment…'))
    act(() => emit({ profileId: 'p-remote', phase: 'forwarding' }))
    assert.ok(banner.container.textContent?.includes('Forwarding local channels…'))
    banner.unmount()
  })

  it('shows ProfilePageSkeleton for the first 1000ms before switching to RemoteConnectLoadingPanel', async () => {
    const remoteRow: ProfileSummary = {
      id: 'p-remote-open', name: 'Remote Box', state: 'stopped', exit: 'system',
      hardware: { cpu: 'x86_64', cores: 4, memoryMib: 8192 }, projects: 0,
      browserCap: 'onServer', location: 'server', runtimeMode: 'direct_host',
      serverName: 'hetzner-vps', encrypted: false,
    }
    api.listProfiles = async () => [remoteRow]
    api.getProfile = () => new Promise(() => {})
    api.onProfileConnectStep = () => noop
    refreshProfiles()
    await waitFor(() => assert.ok(profileSummary('p-remote-open')))

    const view = renderUi(h(ProfilePage, {
      id: 'p-remote-open',
      view: 'overview',
      onView: noop,
      onDeleted: noop,
    }))
    assert.ok(view.container.querySelector('[data-slot="profile-page-skeleton"]'), 'shows ProfilePageSkeleton during the first 1000ms')
    assert.equal(view.container.querySelector('[data-remote-connect-loading]'), null, 'must not flash SSH panel before 1000ms')

    await waitFor(
      () => assert.ok(view.container.querySelector('[data-remote-connect-loading]')),
      { timeout: 2000 },
    )
    view.unmount()
  })
})
