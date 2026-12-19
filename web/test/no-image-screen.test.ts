/* The first-run setup screen (`app/NoImageScreen.tsx`): two-step actionable
   checklist (guest image, optional SSH hosts), warm jargon-free copy,
   collapsible local build instructions, bottom guarantee strip (macOS Keychain
   encryption + zero admin/network changes), and live download/cancel/retry/
   import/upToDate flows. (`ImageGate` and OverviewPage banner tests live in
   `image-gate.test.ts`.) */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { api, type AppSettings, type ImageDownload, type ImageOffer, type LocalImage } from '../src/shared/api.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { resetImageGateForTests } from '../src/app/image-gate-session.ts'
import { NoImageScreen } from '../src/app/NoImageScreen.tsx'
import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'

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

type SavedApi = Pick<
  typeof api,
  'imageOffer' | 'imageDownload' | 'imageDownloadCancel' | 'onImageDownload' | 'findLocalImage' | 'importImage' | 'importImageFrom' | 'setSshConfig' | 'appSettings'
>

const saved: SavedApi = {
  imageOffer: api.imageOffer,
  imageDownload: api.imageDownload,
  imageDownloadCancel: api.imageDownloadCancel,
  onImageDownload: api.onImageDownload,
  findLocalImage: api.findLocalImage,
  importImage: api.importImage,
  importImageFrom: api.importImageFrom,
  setSshConfig: api.setSshConfig,
  appSettings: api.appSettings,
}

afterEach(() => {
  Object.assign(api, saved)
  setLangForTests('en')
  resetImageGateForTests()
})

function mockSetupApi(offer: () => Promise<ImageOffer> = () => Promise.resolve(AVAILABLE_OFFER)) {
  const listeners = new Set<(d: ImageDownload) => void>()
  let cancelled = 0
  let started = 0
  let sshState = false
  let sshConfigPath = BASE_SETTINGS.ssh.configPath
  const sshCalls: boolean[] = []

  api.imageOffer = offer
  api.findLocalImage = async () => null
  api.imageDownload = async () => { started += 1 }
  api.imageDownloadCancel = async () => {
    cancelled += 1
    for (const l of listeners) l({ state: 'cancelled' })
  }
  api.onImageDownload = listener => {
    listeners.add(listener)
    return () => { listeners.delete(listener) }
  }
  api.appSettings = async () => ({
    ...BASE_SETTINGS,
    ssh: { ...BASE_SETTINGS.ssh, writeConfig: sshState, configPath: sshConfigPath },
  })
  api.setSshConfig = async on => {
    sshCalls.push(on)
    sshState = on
    return { ...BASE_SETTINGS, ssh: { ...BASE_SETTINGS.ssh, writeConfig: on, configPath: sshConfigPath } }
  }

  const emit = async (d: ImageDownload) => {
    await act(async () => { for (const l of listeners) l(d) })
  }
  return {
    emit,
    get started() { return started },
    get cancelled() { return cancelled },
    get sshCalls() { return sshCalls },
    setSshState(on: boolean) { sshState = on },
    setSshConfigPath(path: string) { sshConfigPath = path },
  }
}

describe('first-run setup screen', () => {
  it('renders the two-step actionable checklist without tech jargon and keeps guarantees in the footer', async () => {
    mockSetupApi()
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => {} }))

    assert.ok(screen.getByRole('heading', { name: 'Set up anclav' }))
    assert.ok(screen.getByText('VM runtime'))
    assert.ok(screen.getByText('SSH hosts'))
    assert.ok(screen.getByText(/macOS Keychain|Secret Service/))
    assert.ok(screen.getByText("No administrator password required · This computer's network settings are never modified."))
    assert.equal(screen.queryByText(/vault\.enc/), null)
    assert.equal(screen.queryByText(/Ed25519/), null)
    assert.equal(screen.queryByText('~/.ssh/config'), null)
    assert.equal(screen.queryByText(/Orca, T3 Code/), null)

    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Download VM runtime' })))
    assert.ok(screen.getByRole('button', { name: 'Import folder…' }))
    assert.ok(screen.getByRole('button', { name: 'Later' }))

    setLangForTests('ru', ru)
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => {} }))
    assert.ok(screen.getByRole('heading', { name: 'Настройка anclav' }))
    assert.ok(screen.getByText('Права администратора не нужны · Сетевые настройки этого компьютера не изменяются.'))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Скачать образ системы' })))
  })

  it('tucks the local build command inside a collapsible Build locally disclosure when unpublished', async () => {
    mockSetupApi(async () => ({ current: null, state: 'notPublished', image: null, bytes: null, download: null }))
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => {} }))

    const buildToggle = await screen.findByRole('button', { name: 'Build locally' })
    assert.equal(buildToggle.getAttribute('aria-expanded'), 'false')
    await userClick(buildToggle)
    assert.equal(buildToggle.getAttribute('aria-expanded'), 'true')
    assert.ok(screen.getByText(/run-builder\.sh/))
  })

  it('downloads, handles unknown-size and clamped progress, cancels, and transitions to Continue', async () => {
    const stub = mockSetupApi()
    let done = 0
    renderUi(h(NoImageScreen, { onDone: () => { done += 1 }, onLater: () => {} }))

    await userClick(await screen.findByRole('button', { name: 'Download VM runtime' }))
    assert.equal(stub.started, 1)

    await stub.emit({ state: 'running', step: 'download', done: 0, total: 0 })
    assert.ok(screen.getAllByText('Downloading…').length >= 1)
    assert.equal(screen.queryByText('Installing…'), null)

    await stub.emit({ state: 'running', step: 'download', done: BYTES * 2, total: BYTES })
    assert.equal(screen.getByRole('progressbar', { name: 'VM runtime download' }).getAttribute('aria-valuenow'), '100')
    assert.ok(screen.getByText('100%'))

    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(stub.cancelled, 1)
    assert.ok(await screen.findByRole('button', { name: 'Download again' }))

    await userClick(screen.getByRole('button', { name: 'Download again' }))
    await stub.emit({ state: 'running', step: 'check', done: BYTES, total: BYTES })
    assert.ok(screen.queryByRole('button', { name: 'Cancel' }) === null)
    await stub.emit({ state: 'done', image: INSTALLED_IMAGE.id })

    assert.equal(done, 0, 'waits for Continue click')
    assert.ok(screen.getByText('Ready'))
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    assert.equal(done, 1)
  })

  it('treats upToDate offers as Ready with Continue instead of manual import', async () => {
    mockSetupApi(async () => ({ current: INSTALLED_IMAGE.id, state: 'upToDate', image: INSTALLED_IMAGE.id, bytes: null, download: null }))
    let done = 0
    renderUi(h(NoImageScreen, { onDone: () => { done += 1 }, onLater: () => {} }))

    await waitFor(() => assert.ok(screen.getByText('Ready')))
    assert.equal(screen.queryByText('Manual import'), null)
    await userClick(screen.getByRole('button', { name: 'Continue' }))
    assert.equal(done, 1)
  })

  it('retries failed checks, shows inline import errors, and disables Download while importing', async () => {
    let calls = 0
    mockSetupApi(async () => {
      calls += 1
      if (calls === 1) throw new Error('Network offline')
      if (calls === 2) return AVAILABLE_OFFER
      return { current: null, state: 'notPublished', image: null, bytes: null, download: null }
    })

    let resolveImport!: (value: AppSettings | null) => void
    let rejectNextImport = true
    api.importImage = () => new Promise<AppSettings | null>((resolve, reject) => {
      if (rejectNextImport) {
        rejectNextImport = false
        reject(new Error('Folder is missing rootfs'))
        return
      }
      resolveImport = resolve
    })

    let done = 0
    renderUi(h(NoImageScreen, { onDone: () => { done += 1 }, onLater: () => {} }))

    assert.ok(await screen.findByText('Network offline'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))

    const downloadBtn = await screen.findByRole('button', { name: 'Download VM runtime' })
    await userClick(screen.getByRole('button', { name: 'Import folder…' }))
    assert.equal((await screen.findByRole('alert')).textContent, 'Folder is missing rootfs')

    await userClick(screen.getByRole('button', { name: 'Import folder…' }))
    assert.equal(screen.queryByRole('alert'), null)
    assert.equal((downloadBtn as HTMLButtonElement).disabled, true)

    await act(async () => { resolveImport({ ...BASE_SETTINGS, image: INSTALLED_IMAGE }) })
    await userClick(await screen.findByRole('button', { name: 'Continue' }))
    assert.equal(done, 1)
  })

  it('mirrors SSH settings, surfaces inline SSH errors, and locks rapid double-clicks', async () => {
    const stub = mockSetupApi()
    stub.setSshState(true)
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => {} }))

    const toggle = screen.getByRole('switch', { name: 'Add Host entries' })
    await waitFor(() => assert.equal(toggle.getAttribute('aria-checked'), 'true'))

    let resolveFirst!: (s: AppSettings) => void
    let inFlightCalls = 0
    api.setSshConfig = () => new Promise<AppSettings>(resolve => {
      inFlightCalls += 1
      resolveFirst = resolve
    })

    await act(async () => {
      fireEvent.click(toggle)
      fireEvent.click(toggle)
    })
    assert.equal(inFlightCalls, 1, 'rapid double-click sends only one request')

    await act(async () => {
      resolveFirst({ ...BASE_SETTINGS, ssh: { ...BASE_SETTINGS.ssh, writeConfig: false } })
    })
    assert.equal(toggle.getAttribute('aria-checked'), 'false')

    api.setSshConfig = async () => { throw new Error('Permission denied on ~/.ssh/config') }
    await userClick(toggle)
    assert.equal((await screen.findByRole('alert')).textContent, 'Permission denied on ~/.ssh/config')
    assert.equal(toggle.getAttribute('aria-checked'), 'false')

    api.setSshConfig = async on => ({ ...BASE_SETTINGS, ssh: { ...BASE_SETTINGS.ssh, writeConfig: on } })
    await userClick(toggle)
    await waitFor(() => assert.equal(toggle.getAttribute('aria-checked'), 'true'))
    assert.equal(screen.queryByRole('alert'), null)
  })

  it('invokes onLater immediately as an escape hatch', async () => {
    mockSetupApi()
    let later = 0
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => { later += 1 } }))

    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(later, 1)
    await act(async () => {})
  })

  it('offers 1-click Install local image when unpublished and a local image exists on disk', async () => {
    mockSetupApi(async () => ({ current: null, state: 'notPublished', image: null, bytes: null, download: null }))
    const local: LocalImage = {
      path: '/Users/dev/Library/Application Support/Enclave/images/debian-13-20261212t000000z',
      displayPath: '~/Library/Application Support/Enclave/images/debian-13-20261212t000000z',
      id: INSTALLED_IMAGE.id,
      kernel: 'Linux 6.12',
      built: '2026-12-12',
      sizeMib: 2048,
      hasBrowser: true,
    }
    api.findLocalImage = async () => local
    let importedPath = ''
    api.importImageFrom = async path => {
      importedPath = path
      return { ...BASE_SETTINGS, image: INSTALLED_IMAGE }
    }
    let done = 0
    renderUi(h(NoImageScreen, { onDone: () => { done += 1 }, onLater: () => {} }))

    const installBtn = await screen.findByRole('button', { name: 'Install local runtime' })
    assert.ok(screen.getByText('Local VM runtime ready'))
    assert.ok(screen.getByRole('button', { name: 'Import another folder…' }))
    assert.equal(screen.queryByText(/run-builder\.sh/), null, 'no scary build command when local image exists')

    await userClick(installBtn)
    assert.equal(importedPath, local.path)
    await userClick(await screen.findByRole('button', { name: 'Continue' }))
    assert.equal(done, 1)
  })

  it('shows Install local image immediately while imageOffer is still asking', async () => {
    mockSetupApi(() => new Promise<ImageOffer>(() => {}))
    const local: LocalImage = {
      path: '/Users/dev/Library/Application Support/Enclave/images/debian-13-20261212t000000z',
      displayPath: '~/Library/Application Support/Enclave/images/debian-13-20261212t000000z',
      id: INSTALLED_IMAGE.id,
      kernel: 'Linux 6.12',
      built: '2026-12-12',
      sizeMib: 2048,
      hasBrowser: true,
    }
    api.findLocalImage = async () => local
    renderUi(h(NoImageScreen, { onDone: () => {}, onLater: () => {} }))

    assert.ok(await screen.findByRole('button', { name: 'Install local runtime' }))
    assert.ok(screen.getByText('Local VM runtime ready'))
  })
})
