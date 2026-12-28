/* 3-step first-run onboarding tests (`OnboardingScreen`, `ImageGate`):
   Step 1 local vs remote server + background download, top-right language
   dropdown draft persistence across reload, Step 2 live theme/size/behavior
   controls, Step 3 opt-in telemetry + live JSON preview + Skip setup + server
   mode routing & later on-demand reopen of `NoImageScreen`. */
import { strict as assert } from 'node:assert'
import { after, afterEach, before, describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import {
  api, type AppSettings, type ImageDownload, type ImageOffer, type TelemetryView,
} from '../src/shared/api.ts'
import { DEFAULT_APPEARANCE, loadAppearance, saveAppearance } from '../src/shared/appearance.ts'
import { matchColorPreset } from '../src/shared/color-math.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { subscribeTelemetryState } from '../src/shared/telemetry-store.ts'
import {
  isOnboardingDone, readOnboardingDraft, resetImageGateForTests, resetImageGateMemoryForTests,
} from '../src/app/image-gate-session.ts'
import { ImageGate } from '../src/app/ImageGate.tsx'
import { OnboardingScreen } from '../src/app/OnboardingScreen.tsx'

// Without IntersectionObserver, `NearView` mounts every code block in happy-dom.
const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

const BYTES = 412_000_000

const BASE_SETTINGS: AppSettings = {
  image: null,
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: {
    stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10,
    tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0,
  },
  updateHarnesses: true,
  menuBarIcon: true,
  toolAskAlert: 'notify',
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include "~/ssh_config"' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.3.9', build: 'test' },
}

const AVAILABLE_OFFER: ImageOffer = {
  current: null,
  state: 'available',
  image: 'debian-13-20261212t000000z',
  bytes: BYTES,
  download: null,
}

function makeTelemetryView(overrides: Partial<TelemetryView> = {}): TelemetryView {
  return {
    enabled: false,
    asked: false,
    envDisabled: false,
    installId: null,
    endpoint: 'https://telemetry.anclav.sh/v1/ping',
    previewJson: JSON.stringify({ schema: 1, appVersion: '0.3.9', os: 'macos' }, null, 2),
    ...overrides,
  }
}

const saved = {
  imageOffer: api.imageOffer,
  imageDownload: api.imageDownload,
  imageDownloadCancel: api.imageDownloadCancel,
  onImageDownload: api.onImageDownload,
  findLocalImage: api.findLocalImage,
  importImage: api.importImage,
  importImageFrom: api.importImageFrom,
  appSettings: api.appSettings,
  listServers: api.listServers,
  setLanguage: api.setLanguage,
  setUiSize: api.setUiSize,
  setMenuBarIcon: api.setMenuBarIcon,
  setIdle: api.setIdle,
  telemetryState: api.telemetryState,
  setTelemetry: api.setTelemetry,
}

afterEach(() => {
  Object.assign(api, saved)
  window.history.replaceState(null, '', '/')
  saveAppearance(DEFAULT_APPEARANCE)
  setLangForTests('en')
  resetImageGateForTests()
})

function mockOnboardingApi(telemetryOverrides: Partial<TelemetryView> = {}) {
  const downloadListeners = new Set<(d: ImageDownload) => void>()
  const telemetryCalls: [boolean, boolean][] = []
  const languageCalls: string[] = []
  const uiSizeCalls: number[] = []
  const menuBarCalls: boolean[] = []
  const idleCalls: AppSettings['idle'][] = []
  let downloadStarts = 0
  let currentSettings: AppSettings = { ...BASE_SETTINGS, idle: { ...BASE_SETTINGS.idle } }

  api.imageOffer = async () => AVAILABLE_OFFER
  api.findLocalImage = async () => null
  api.listServers = async () => []
  api.imageDownload = async () => { downloadStarts += 1 }
  api.imageDownloadCancel = async () => {}
  api.onImageDownload = listener => {
    downloadListeners.add(listener)
    return () => { downloadListeners.delete(listener) }
  }
  api.appSettings = async () => ({ ...currentSettings, idle: { ...currentSettings.idle } })
  api.setLanguage = async next => { languageCalls.push(next) }
  api.setUiSize = async next => { uiSizeCalls.push(next); return next }
  api.setMenuBarIcon = async on => {
    menuBarCalls.push(on)
    currentSettings = { ...currentSettings, menuBarIcon: on }
    return currentSettings
  }
  api.setIdle = async value => {
    idleCalls.push(value)
    currentSettings = { ...currentSettings, idle: value }
    return currentSettings
  }
  api.telemetryState = async () => makeTelemetryView(telemetryOverrides)
  api.setTelemetry = async (enabled, asked) => {
    telemetryCalls.push([enabled, asked])
    return makeTelemetryView({ ...telemetryOverrides, enabled, asked })
  }

  const emitDownload = async (d: ImageDownload) => {
    await act(async () => { for (const l of downloadListeners) l(d) })
  }

  return {
    telemetryCalls,
    languageCalls,
    uiSizeCalls,
    menuBarCalls,
    idleCalls,
    emitDownload,
    get downloadStarts() { return downloadStarts },
  }
}

describe('3-step first-run onboarding', () => {
  it('defaults to local mode, starts background download on Download & continue, and skips download in server mode', async () => {
    const stub = mockOnboardingApi()
    const v1 = renderUi(h(OnboardingScreen, { onDone: () => {}, onSkip: () => {} }))

    const localCard = screen.getByRole('radio', { name: /This computer/ })
    const serverCard = screen.getByRole('radio', { name: /Remote server \(VPS\)/ })
    assert.equal(localCard.getAttribute('aria-checked'), 'true')
    assert.equal(serverCard.getAttribute('aria-checked'), 'false')
    assert.ok(screen.getByRole('button', { name: 'Import image…' }))

    const primary = await screen.findByRole('button', { name: 'Download & continue' })
    await userClick(primary)
    assert.equal(stub.downloadStarts, 1)
    assert.ok(screen.getByRole('heading', { name: 'Look & feel' }))

    await stub.emitDownload({ state: 'running', step: 'download', done: BYTES / 2, total: BYTES })
    assert.ok(screen.getByText('Downloading VM runtime… 50%'))
    v1.unmount()

    const stub2 = mockOnboardingApi()
    renderUi(h(OnboardingScreen, { onDone: () => {}, onSkip: () => {} }))
    await screen.findByRole('button', { name: 'Download & continue' })
    await userClick(screen.getByRole('radio', { name: /Remote server \(VPS\)/ }))
    assert.equal(screen.queryByRole('button', { name: 'Import image…' }), null)
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    assert.equal(stub2.downloadStarts, 0, 'server mode skips downloading local VM runtime')
    assert.ok(screen.getByRole('heading', { name: 'Look & feel' }))
  })

  it('saves onboarding draft on language switch and restores exact step and mode after simulated reload', async () => {
    const stub = mockOnboardingApi()
    // Keep setLanguage pending in test so window.location.reload() is simulated explicitly below.
    api.setLanguage = next => {
      stub.languageCalls.push(next)
      return new Promise(() => {})
    }
    const v1 = renderUi(h(OnboardingScreen, { onDone: () => {}, onSkip: () => {} }))

    await userClick(screen.getByRole('radio', { name: /Remote server \(VPS\)/ }))
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    assert.ok(screen.getByRole('heading', { name: 'Look & feel' }))

    await userClick(screen.getByRole('combobox', { name: 'Language' }))
    await userPress(await screen.findByRole('option', { name: 'Русский' }))
    assert.deepEqual(stub.languageCalls, ['ru'])
    assert.deepEqual(readOnboardingDraft(), { step: 2, mode: 'server' })
    v1.unmount()

    // Simulate reload into Russian locale with sessionStorage draft intact.
    resetImageGateMemoryForTests()
    setLangForTests('ru', ru)
    renderUi(h(OnboardingScreen, { onDone: () => {}, onSkip: () => {} }))
    assert.ok(screen.getByRole('heading', { name: 'Внешний вид' }))
    await userClick(screen.getByRole('button', { name: 'Продолжить' }))
    assert.ok(screen.getByText('Режим удалённого сервера'))
  })

  it('applies colour preset, interface size, menu bar icon, and idle auto-stop live on Step 2', async () => {
    const stub = mockOnboardingApi()
    renderUi(h(OnboardingScreen, { initialSettings: BASE_SETTINGS, onDone: () => {}, onSkip: () => {} }))

    await userClick(screen.getByRole('radio', { name: /Remote server \(VPS\)/ }))
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    assert.ok(screen.getByRole('heading', { name: 'Look & feel' }))

    await userClick(screen.getByRole('button', { name: 'Midnight' }))
    assert.equal(matchColorPreset(loadAppearance().colors), 'midnight')

    await userClick(screen.getByRole('button', { name: 'Large' }))
    assert.equal(loadAppearance().uiSize, 19)
    await waitFor(() => assert.deepEqual(stub.uiSizeCalls, [19]))

    const menuBarSwitch = screen.getByRole('switch', { name: 'System tray icon' })
    assert.equal(menuBarSwitch.getAttribute('aria-checked'), 'true')
    await userClick(menuBarSwitch)
    await waitFor(() => assert.deepEqual(stub.menuBarCalls, [false]))
    assert.equal(menuBarSwitch.getAttribute('aria-checked'), 'false')

    const idleSwitch = screen.getByRole('switch', { name: 'Auto-stop idle machines' })
    assert.equal(idleSwitch.getAttribute('aria-checked'), 'true')
    await userClick(idleSwitch)
    await waitFor(() => assert.equal(stub.idleCalls.length, 1))
    assert.equal(stub.idleCalls[0].stop, false)
    assert.equal(idleSwitch.getAttribute('aria-checked'), 'false')
  })

  it('keeps telemetry OFF by default, opens Preview JSON, and only persists telemetry when explicitly opted in', async () => {
    const stub = mockOnboardingApi()
    const published: TelemetryView[] = []
    const unsub = subscribeTelemetryState(v => published.push(v))
    let doneCount = 0
    try {
      const v1 = renderUi(h(OnboardingScreen, {
        initialSettings: BASE_SETTINGS,
        hasProfiles: false,
        onDone: () => { doneCount += 1 },
        onSkip: () => {},
      }))
      await userClick(await screen.findByRole('button', { name: 'Download & continue' }))
      await userClick(screen.getByRole('button', { name: 'Continue' }))

      const checkbox = await screen.findByRole('checkbox', { name: 'Help improve anclav' })
      assert.equal(checkbox.getAttribute('aria-checked'), 'false', 'strictly OFF by default')

      await userClick(screen.getByRole('button', { name: 'Preview JSON' }))
      const dialog = await screen.findByRole('dialog')
      assert.ok(dialog.textContent?.includes('https://telemetry.anclav.sh/v1/ping'))
      assert.ok(dialog.textContent?.includes('"appVersion": "0.3.9"'))
      assert.equal(checkbox.getAttribute('aria-checked'), 'false', 'Preview JSON must not toggle opt-in')
      await userClick(screen.getAllByRole('button', { name: 'Close' })[0])
      await waitFor(() => assert.equal(screen.queryByRole('dialog'), null))

      await userClick(checkbox)
      assert.equal(checkbox.getAttribute('aria-checked'), 'true')
      assert.ok(screen.getByText('Thanks — helps prioritize fixes for your OS.'))

      const finishBtn = screen.getByRole('button', { name: 'Open anclav' })
      await userClick(finishBtn)
      await userClick(finishBtn)
      await waitFor(() => assert.deepEqual(stub.telemetryCalls, [[true, true]]))
      assert.equal(doneCount, 2)
      assert.equal(isOnboardingDone(), true)
      assert.equal(published.at(-1)?.enabled, true)
      v1.unmount()

      // Fresh launch: Skip setup leaves telemetry asked=false (no setTelemetry call) and marks onboardingDone.
      resetImageGateForTests()
      const stub2 = mockOnboardingApi()
      let skipCount = 0
      const v2 = renderUi(h(OnboardingScreen, { onDone: () => {}, onSkip: () => { skipCount += 1 } }))
      await act(async () => {})
      await userClick(screen.getByRole('button', { name: 'Skip setup' }))
      await act(async () => {})
      assert.deepEqual(stub2.telemetryCalls, [])
      assert.equal(skipCount, 1)
      assert.equal(isOnboardingDone(), true)
      v2.unmount()

      // Fresh launch with default OFF checkbox left unchecked does NOT call setTelemetry so earned prompt can ask later.
      resetImageGateForTests()
      const stub3 = mockOnboardingApi()
      renderUi(h(OnboardingScreen, { initialSettings: BASE_SETTINGS, onDone: () => {}, onSkip: () => {} }))
      await userClick(await screen.findByRole('button', { name: 'Download & continue' }))
      await userClick(screen.getByRole('button', { name: 'Continue' }))
      await screen.findByRole('checkbox', { name: 'Help improve anclav' })
      await userClick(screen.getByRole('button', { name: 'Open anclav' }))
      await act(async () => {})
      assert.deepEqual(stub3.telemetryCalls, [])
      assert.equal(isOnboardingDone(), true)
    } finally {
      unsub()
    }
  })

  it('forces onboarding in browser preview via ?onboarding=1 even when an image is already installed', async () => {
    mockOnboardingApi()
    api.appSettings = async () => ({
      ...BASE_SETTINGS,
      image: { id: 'debian-13-preview', kernel: '6.12', built: '2026-12-12', sizeMib: 2048, outdated: false },
    })
    window.history.replaceState(null, '', '/?onboarding=1')

    renderUi(h(ImageGate))
    assert.ok(await screen.findByRole('heading', { name: 'Where will your profiles run?' }))
    await userClick(screen.getByRole('button', { name: 'Skip setup' }))
    assert.equal(screen.queryByRole('heading', { name: 'Where will your profiles run?' }), null)
  })

  it('routes server mode finish to onConnectServer and reopens NoImageScreen on demand via reopenTick', async () => {
    const stub = mockOnboardingApi()
    const connectServerCalls: number[] = []
    function Host({ onConnectServer }: { onConnectServer: () => void }) {
      const [tick, setTick] = useState(0)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setTick(n => n + 1) }, 'Install local later'),
        h(ImageGate, { reopenTick: tick, onConnectServer }),
      )
    }

    renderUi(h(Host, { onConnectServer: () => { connectServerCalls.push(1) } }))
    assert.ok(await screen.findByRole('heading', { name: 'Where will your profiles run?' }))
    await userClick(screen.getByRole('radio', { name: /Remote server \(VPS\)/ }))
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    await userClick(screen.getByRole('button', { name: 'Continue' }))

    assert.ok(screen.getByText('Remote server mode'))
    await userClick(screen.getByRole('button', { name: 'Connect a server' }))
    assert.equal(connectServerCalls.length, 1)
    assert.equal(stub.downloadStarts, 0)
    assert.equal(screen.queryByRole('heading', { name: 'You are all set' }), null)

    // Later the server user clicks Finish setup -> opens NoImageScreen so they can download the VM image.
    await userClick(screen.getByRole('button', { name: 'Install local later' }))
    assert.ok(await screen.findByRole('heading', { name: 'Set up anclav' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Download VM runtime' })))
  })
})
