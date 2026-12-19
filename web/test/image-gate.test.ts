/* `ImageGate` lifecycle and `OverviewPage` missing-image banner tests
   (split from `no-image-screen.test.ts` to keep every test file <= 400 lines). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { api, type AppSettings, type ImageOffer } from '../src/shared/api.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { resetImageGateForTests, resetImageGateMemoryForTests } from '../src/app/image-gate-session.ts'
import { ImageGate } from '../src/app/ImageGate.tsx'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'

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

type SavedApi = Pick<typeof api, 'imageOffer' | 'onImageDownload' | 'findLocalImage' | 'appSettings' | 'listServers'>

const saved: SavedApi = {
  imageOffer: api.imageOffer,
  onImageDownload: api.onImageDownload,
  findLocalImage: api.findLocalImage,
  appSettings: api.appSettings,
  listServers: api.listServers,
}

afterEach(() => {
  Object.assign(api, saved)
  setLangForTests('en')
  resetImageGateForTests()
})

function mockOffer() {
  api.imageOffer = () => Promise.resolve(AVAILABLE_OFFER)
  api.findLocalImage = async () => null
  api.onImageDownload = () => () => {}
  api.listServers = async () => []
}

describe('ImageGate & OverviewPage setup banner', () => {
  it('opens the setup screen when no guest image is installed', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null, ssh: { ...BASE_SETTINGS.ssh, writeConfig: true } })
    renderUi(h(ImageGate))

    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
    assert.equal(screen.getByRole('switch', { name: 'Add Host entries' }).getAttribute('aria-checked'), 'true')
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Download VM runtime' })))
  })

  it('stays dismissed across remount and simulated language-switch reload after Later', async () => {
    mockOffer()
    let settingsCalls = 0
    api.appSettings = async () => {
      settingsCalls += 1
      return { ...BASE_SETTINGS, image: null }
    }
    const first = renderUi(h(ImageGate))
    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
    first.unmount()

    // Simulate window.location.reload() on language switch: module memory resets, sessionStorage persists.
    resetImageGateMemoryForTests()
    const callsBefore = settingsCalls
    renderUi(h(ImageGate))
    await act(async () => {})
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
    assert.equal(settingsCalls, callsBefore, 'does not even re-query settings once dismissed for this session')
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
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)
  })

  it('reopens setup screen on demand via reopenTick even after Later was dismissed', async () => {
    mockOffer()
    api.appSettings = async () => ({ ...BASE_SETTINGS, image: null })
    function Host() {
      const [tick, setTick] = useState(0)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setTick(n => n + 1) }, 'Reopen setup'),
        h(ImageGate, { reopenTick: tick }),
      )
    }
    renderUi(h(Host))
    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(screen.queryByRole('heading', { name: 'Set up anclav' }), null)

    await userClick(screen.getByRole('button', { name: 'Reopen setup' }))
    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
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
})
