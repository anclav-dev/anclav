/* `ImageGate` lifecycle and `OverviewPage` missing-image banner tests
   (split from `no-image-screen.test.ts` to keep every test file <= 400 lines). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, errorDetail, type AppSettings, type CoreErrorCode, type ImageOffer } from '../src/shared/api.ts'
import { listenCrossWindowToastActions, onRequestImageSetup, showFailure } from '../src/shared/failure-toast.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { clearSpotlight } from '../src/shared/lib/spotlight.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS } from '../src/shared/storage.ts'
import { showError } from '../src/shared/ui/error-toast.ts'
import { resetImageGateForTests, resetImageGateMemoryForTests } from '../src/app/image-gate-session.ts'
import { ImageGate } from '../src/app/ImageGate.tsx'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'

const BYTES = 412_000_000

const INSTALLED_IMAGE = {
  id: 'debian-13-20261212t000000z',
  kernel: '6.12',
  built: '2026-12-12',
  sizeMib: 2048,
  outdated: false,
}

const BASE_SETTINGS: AppSettings = {
  image: null,
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
  updateHarnesses: true,
  menuBarIcon: true,
  toolAskAlert: 'notify',
  ssh: {
    writeConfig: false,
    configPath: '~/.ssh/config',
    includeLine: 'Include "~/Library/Application Support/Anclav/ssh_config"',
  },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

const AVAILABLE_OFFER: ImageOffer = {
  current: null,
  state: 'available',
  image: 'debian-13-20261212t000000z',
  bytes: BYTES,
  download: null,
}

type SavedApi = Pick<typeof api, 'imageOffer' | 'onImageDownload' | 'findLocalImage' | 'appSettings' | 'listServers' | 'listProfiles' | 'telemetryState' | 'setTelemetry'>

const saved: SavedApi = {
  imageOffer: api.imageOffer,
  onImageDownload: api.onImageDownload,
  findLocalImage: api.findLocalImage,
  appSettings: api.appSettings,
  listServers: api.listServers,
  listProfiles: api.listProfiles,
  telemetryState: api.telemetryState,
  setTelemetry: api.setTelemetry,
}

afterEach(() => {
  Object.assign(api, saved)
  refreshProfiles()
  clearSpotlight()
  window.location.hash = ''
  setLangForTests('en')
  resetImageGateForTests()
})

function mockOffer() {
  api.imageOffer = () => Promise.resolve(AVAILABLE_OFFER)
  api.findLocalImage = async () => null
  api.onImageDownload = () => () => {}
  api.listServers = async () => []
  api.telemetryState = async () => ({
    enabled: false,
    asked: false,
    envDisabled: false,
    installId: null,
    endpoint: 'https://telemetry.anclav.sh/v1/ping',
    previewJson: '{}',
  })
  api.setTelemetry = async (enabled, asked) => ({
    enabled,
    asked,
    envDisabled: false,
    installId: null,
    endpoint: 'https://telemetry.anclav.sh/v1/ping',
    previewJson: '{}',
  })
}

describe('ImageGate & OverviewPage setup banner', () => {
  it('opens the 3-step onboarding screen on first run when no guest image is installed', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null, ssh: { ...BASE_SETTINGS.ssh, writeConfig: true } })
    renderUi(h(ImageGate))

    assert.ok(await screen.findByRole('heading', { name: 'Where will your profiles run?' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Download & continue' })))
  })

  it('stays dismissed across remount and simulated reload after Skip setup', async () => {
    mockOffer()
    let settingsCalls = 0
    api.appSettings = async () => {
      settingsCalls += 1
      return { ...BASE_SETTINGS, image: null }
    }
    const first = renderUi(h(ImageGate))
    assert.ok(await screen.findByRole('heading', { name: 'Where will your profiles run?' }))
    await userClick(screen.getByRole('button', { name: 'Skip setup' }))
    assert.equal(screen.queryByRole('heading', { name: 'Where will your profiles run?' }), null)
    first.unmount()

    // Simulate app reload: module memory resets, localStorage/sessionStorage persist.
    resetImageGateMemoryForTests()
    const callsBefore = settingsCalls
    renderUi(h(ImageGate))
    await act(async () => {})
    assert.equal(screen.queryByRole('heading', { name: 'Where will your profiles run?' }), null)
    assert.equal(settingsCalls, callsBefore, 'does not even re-query settings once onboarding was skipped')
  })

  it('renders nothing when a guest image is already installed', async () => {
    mockOffer()
    let asked = 0
    api.appSettings = async () => {
      asked += 1
      return { ...BASE_SETTINGS, image: INSTALLED_IMAGE }
    }
    renderUi(h(ImageGate))

    await waitFor(() => assert.equal(asked, 1))
    assert.equal(screen.queryByRole('heading', { name: 'Where will your profiles run?' }), null)
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
  })

  it('reopens NoImageScreen on demand via reopenTick even after onboarding was skipped', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null, ssh: { ...BASE_SETTINGS.ssh, writeConfig: true } })
    function Host() {
      const [tick, setTick] = useState(0)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setTick(n => n + 1) }, 'Reopen setup'),
        h(ImageGate, { reopenTick: tick }),
      )
    }
    renderUi(h(Host))
    assert.ok(await screen.findByRole('heading', { name: 'Where will your profiles run?' }))
    await userClick(screen.getByRole('button', { name: 'Skip setup' }))
    assert.equal(screen.queryByRole('heading', { name: 'Where will your profiles run?' }), null)

    await userClick(screen.getByRole('button', { name: 'Reopen setup' }))
    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
    assert.equal(screen.getByRole('switch', { name: 'Add Host entries' }).getAttribute('aria-checked'), 'true')
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Download VM runtime' })))
  })

  it('does not auto-open a phantom modal when mounted with a pre-existing non-zero reopenTick', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: INSTALLED_IMAGE })
    renderUi(h(ImageGate, { reopenTick: 3 }))
    await act(async () => {})
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
  })

  it('shows a compact Finish setup banner on OverviewPage when no guest image is installed', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null })
    let setupClicks = 0
    renderUi(h(OverviewPage, {
      onOpen: () => {},
      onNew: () => {},
      onSwitcher: () => {},
      onSetupImage: () => { setupClicks += 1 },
    }))

    const btn = await screen.findByRole('button', { name: 'Finish setup' })
    assert.ok(screen.getByText('No VM runtime installed yet. Finish setup or connect a remote server.'))
    await userClick(btn)
    assert.equal(setupClicks, 1)
  })

  it('skips the first-run setup screen in Thin Client mode when a usable remote server exists', async () => {
    mockOffer()
    let asked = 0
    api.appSettings = async () => {
      asked += 1
      return { ...BASE_SETTINGS, image: null }
    }
    api.listServers = async () => [{
      id: '7a7a7a7a7a7a7a7a',
      name: 'hetzner-vps',
      host: '203.0.113.7',
      port: 22,
      user: 'agent',
      isRoot: false,
      profiles: [],
      defaultMode: 'direct_host',
      supportsMicroVm: false,
      supportsDirectHost: true,
      hasDirectProfile: false,
      ownKey: null,
      publicKey: null,
      route: { kind: 'system', hasPassword: false },
      autoStart: true,
      health: { state: 'checked', hop: null, reason: null, facts: null, problems: ['noKvm'] },
      usable: true,
      installable: true,
    }]
    renderUi(h(ImageGate))

    await waitFor(() => assert.equal(asked, 1))
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
  })

  it('hides KPI strip and machines list on OverviewPage when zero profiles exist', async () => {
    mockOffer()
    api.listProfiles = async () => []
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: INSTALLED_IMAGE })
    refreshProfiles()
    let newClicks = 0
    const { container } = renderUi(h(OverviewPage, {
      onOpen: () => {},
      onNew: () => { newClicks += 1 },
      onSwitcher: () => {},
    }))

    assert.ok(await screen.findByRole('heading', { name: 'Create your first profile' }))
    assert.ok(container.querySelector('[data-overview-empty]'))
    assert.ok(screen.getByText('Isolated VM · Browser · Vault'))
    assert.equal(screen.queryByText('CPU'), null)
    assert.equal(screen.queryByText('RAM'), null)
    assert.equal(screen.queryByText('Disk'), null)
    await userClick(screen.getByRole('button', { name: 'New profile' }))
    assert.equal(newClicks, 1)
  })

  it('routes Finish setup failure toast action directly to onRequestImageSetup listener', async () => {
    let setupCalls = 0
    const off = onRequestImageSetup(() => { setupCalls += 1 })
    try {
      renderUi(h('div'))
      await act(async () => {
        showFailure('Start failed', new CoreError({ kind: 'noImage', code: 'noImage', params: {} }))
      })
      const btn = await screen.findByRole('button', { name: 'Finish setup' })
      await userClick(btn)
      assert.equal(setupCalls, 1)
    } finally {
      off()
    }
  })

  it('routes Finish setup error toast action from showError and cross-window events to onRequestImageSetup', async () => {
    let setupCalls = 0
    const off = onRequestImageSetup(() => { setupCalls += 1 })
    const stopCross = listenCrossWindowToastActions()
    try {
      renderUi(h('div'))
      await act(async () => {
        showError(new CoreError({ kind: 'noImage', code: 'noImage', params: {} }))
      })
      const btn = await screen.findByRole('button', { name: 'Finish setup' })
      await userClick(btn)
      assert.equal(setupCalls, 1)

      window.dispatchEvent(new StorageEvent('storage', {
        key: STORAGE_KEYS.crossWindowToastAction.name,
        newValue: JSON.stringify({ type: 'noImage', nonce: 'img-gate-cross-1' }),
      }))
      assert.equal(setupCalls, 2)
    } finally {
      stopCross()
      off()
    }
  })

  it('hoists ImageSettings to the top of Settings → Machines when image is missing or outdated', async () => {
    mockOffer()
    window.location.hash = '#settings/machines'

    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null })
    const missing = renderUi(h(SettingsPage))
    await waitFor(() => {
      const body = missing.container.querySelector('[data-settings-section-body="machines"]')
      assert.equal(body?.firstElementChild?.getAttribute('data-spotlight-target'), 'settings:guest-image')
    })
    missing.unmount()

    api.appSettings = async () => ({ ...BASE_SETTINGS, image: { ...INSTALLED_IMAGE, outdated: true } })
    const outdated = renderUi(h(SettingsPage))
    await waitFor(() => {
      const body = outdated.container.querySelector('[data-settings-section-body="machines"]')
      assert.equal(body?.firstElementChild?.getAttribute('data-spotlight-target'), 'settings:guest-image')
    })
    outdated.unmount()

    api.appSettings = async () => ({ ...BASE_SETTINGS, image: INSTALLED_IMAGE })
    const ok = renderUi(h(SettingsPage))
    await waitFor(() => {
      const body = ok.container.querySelector('[data-settings-section-body="machines"]')
      assert.ok(body?.querySelector('[data-spotlight-target="settings:guest-image"]'))
      assert.notEqual(body?.firstElementChild?.getAttribute('data-spotlight-target'), 'settings:guest-image')
    })
  })

  it('falls back to a non-empty message for Windows host snake_case CoreError codes', () => {
    const err = new CoreError({
      kind: 'failed',
      code: 'invalid_path' as CoreErrorCode,
      params: { detail: 'symlinks are not allowed' },
    })
    assert.equal(err.message, 'Something went wrong.')
    assert.equal(errorDetail(err), 'symlinks are not allowed')
  })
})
