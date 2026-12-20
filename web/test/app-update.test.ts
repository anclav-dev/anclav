/* Settings → General → About: opt-in app update check UI states and URL allowlist. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { SidebarUpdateButton } from '../src/app/SidebarUpdateButton.tsx'
import { AboutSettings, VersionRow } from '../src/features/settings/components/AppSections.tsx'
import { isSafeAppReleaseUrl } from '../src/features/settings/components/app-update.ts'
import { api, CoreError, type AppUpdateCheck } from '../src/shared/api.ts'
import {
  checkAppUpdate,
  resetAppUpdateStoreForTest,
  startAppUpdateMonitor,
} from '../src/shared/app-update-store.ts'
import { publishWinEngineReadiness, resetWinEngineStoreForTests } from '../src/shared/win-engine-store.ts'

const UP_TO_DATE: AppUpdateCheck = {
  currentVersion: '0.1.0',
  latestVersion: '0.1.0',
  updateAvailable: false,
  releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.1.0',
}

const UPDATE_AVAILABLE: AppUpdateCheck = {
  currentVersion: '0.1.0',
  latestVersion: '0.2.0',
  updateAvailable: true,
  releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0',
  publishedAt: '2026-12-13T00:00:00Z',
}

describe('VersionRow app update check', () => {
  afterEach(() => resetAppUpdateStoreForTest())
  it('stays strictly opt-in on mount and shows up-to-date status after clicking Check for updates', async () => {
    let calls = 0
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => {
        calls += 1
        return UP_TO_DATE
      },
    }))

    assert.equal(calls, 0, 'must never query GitHub automatically on mount')
    assert.ok(screen.getByText('0.1.0'))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Up to date (v0.1.0)')))
    assert.equal(calls, 1)
    assert.equal(screen.queryByRole('link'), null)
  })

  it('shows Update available with an allowlisted GitHub Release link and invokes openRelease on click', async () => {
    const opened: string[] = []
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => UPDATE_AVAILABLE,
      openRelease: async url => { opened.push(url) },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Update available: v0.2.0')))

    const link = screen.getByRole('link', { name: 'View release on GitHub' })
    assert.equal(link.getAttribute('href'), UPDATE_AVAILABLE.releaseUrl)
    assert.equal(link.getAttribute('rel'), 'noopener noreferrer')

    await userClick(link)
    assert.deepEqual(opened, [UPDATE_AVAILABLE.releaseUrl])
  })

  it('omits the release link when the URL fails the strict allowlist', async () => {
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => ({
        ...UPDATE_AVAILABLE,
        releaseUrl: 'https://evil.example/anclav-dev/anclav/releases/tag/v0.2.0',
      }),
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Update available: v0.2.0')))
    assert.equal(screen.queryByRole('link'), null, 'disallowed URL must never render as a link')
  })

  it('shows clear inline errors for 404 (not published yet) and offline failures', async () => {
    let attempt = 0
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => {
        attempt += 1
        if (attempt === 1) {
          throw new CoreError({ kind: 'failed', code: 'appUpdate', params: { why: 'notPublished' } })
        }
        throw new CoreError({ kind: 'failed', code: 'appUpdate', params: { why: 'unreachable' } })
      },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => {
      const alert = screen.getByRole('alert')
      assert.match(alert.textContent ?? '', /No anclav release is published on GitHub yet/)
    })

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => {
      const alert = screen.getByRole('alert')
      assert.match(alert.textContent ?? '', /Could not reach GitHub Releases/)
    })
  })

  it('shows Download update for installable releases and Restart to update when ready', async () => {
    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true, downloadBytes: 39_000_000 },
      progress: { state: 'idle' },
    })
    const view = renderUi(h(VersionRow, { version: '0.1.0' }))
    assert.ok(screen.getByRole('button', { name: 'Download update' }))
    view.unmount()

    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true },
      progress: { state: 'ready', version: '0.2.0' },
    })
    renderUi(h(VersionRow, { version: '0.1.0' }))
    assert.ok(screen.getByRole('button', { name: 'Restart to update' }))
    assert.ok(screen.getByText(/Update ready \(v0\.2\.0\)/))
  })
})

describe('SidebarUpdateButton states', () => {
  afterEach(() => resetAppUpdateStoreForTest())

  it('stays hidden when idle or dismissed, and shows popover details when available', async () => {
    resetAppUpdateStoreForTest({ check: UP_TO_DATE, progress: { state: 'idle' } })
    const empty = renderUi(h(SidebarUpdateButton))
    assert.equal(empty.container.textContent, '')
    empty.unmount()

    resetAppUpdateStoreForTest({
      check: {
        ...UPDATE_AVAILABLE,
        canInstall: true,
        downloadBytes: 38_000_000,
        notes: 'Faster scrolling and signed updates.',
      },
      progress: { state: 'idle' },
    })
    renderUi(h(SidebarUpdateButton))
    const trigger = screen.getByRole('button', { name: /Update available/ })
    assert.ok(trigger)
    await userClick(trigger)
    await waitFor(() => assert.ok(screen.getByText('Faster scrolling and signed updates.')))
    assert.ok(screen.getByRole('button', { name: 'Download update' }))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: /Update available/ }), null))
  })

  it('renders downloading progress, verifying, ready restart CTA, and failed retry cleanly', () => {
    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true },
      progress: { state: 'downloading', version: '0.2.0', done: 20_000_000, total: 40_000_000 },
    })
    const dl = renderUi(h(SidebarUpdateButton))
    const bar = screen.getByRole('progressbar')
    assert.equal(bar.getAttribute('aria-valuenow'), '50')
    assert.ok(screen.getByRole('button', { name: 'Cancel download' }))
    dl.unmount()

    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true },
      progress: { state: 'verifying', version: '0.2.0' },
    })
    const ver = renderUi(h(SidebarUpdateButton))
    assert.ok(screen.getByText('Verifying update…'))
    ver.unmount()

    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true },
      progress: { state: 'ready', version: '0.2.0' },
    })
    const ready = renderUi(h(SidebarUpdateButton))
    assert.ok(screen.getByRole('button', { name: /Restart to update/ }))
    ready.unmount()

    resetAppUpdateStoreForTest({
      check: { ...UPDATE_AVAILABLE, canInstall: true },
      progress: {
        state: 'failed',
        version: '0.2.0',
        error: { kind: 'failed', code: 'appUpdate', params: { why: 'unreachable' } },
      },
    })
    renderUi(h(SidebarUpdateButton))
    assert.ok(screen.getByText('Update failed'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
  })
  it('renders and toggles the Automatic updates switch in AboutSettings', async () => {
    resetAppUpdateStoreForTest({ autoUpdate: true })
    renderUi(h(AboutSettings, { value: { version: '0.2.1', build: 'dev' } }))
    const toggle = screen.getByRole('switch', { name: 'Automatic updates' })
    assert.equal(toggle.getAttribute('aria-checked'), 'true')
    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-checked'), 'false')
    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-checked'), 'true')
  })

  it('re-triggers silent startup check when Windows engine becomes runnable mid-flight', async () => {
    const saved = {
      onAppUpdate: api.onAppUpdate,
      appUpdateStatus: api.appUpdateStatus,
      telemetryState: api.telemetryState,
      checkAppUpdate: api.checkAppUpdate,
    }
    const w = window as { __TAURI_INTERNALS__?: unknown }
    const hadTauri = '__TAURI_INTERNALS__' in w
    const prevTauri = w.__TAURI_INTERNALS__
    w.__TAURI_INTERNALS__ = {}

    let checkCalls = 0
    let rejectFirst!: (err: Error) => void
    api.onAppUpdate = () => () => {}
    api.appUpdateStatus = async () => ({ state: 'idle' })
    api.telemetryState = async () => ({
      enabled: false,
      asked: true,
      envDisabled: false,
      installId: null,
      endpoint: '',
      previewJson: '{}',
    })
    api.checkAppUpdate = () => {
      checkCalls += 1
      if (checkCalls === 1) {
        return new Promise<AppUpdateCheck>((_, reject) => { rejectFirst = reject })
      }
      return Promise.resolve(UP_TO_DATE)
    }

    try {
      startAppUpdateMonitor()
      const first = checkAppUpdate({ silent: true, background: true })
      await waitFor(() => assert.equal(checkCalls, 1))
      publishWinEngineReadiness({
        state: 'ready',
        probe: {
          arch: 'x86_64',
          kernel: '6.6.87-microsoft-standard-WSL2',
          cpu_virt: 'intel_vmx',
          kvm: 'read_write',
          fuse_rw: true,
          interop_blocked: true,
          engine_version: '0.3.9',
        },
      })
      rejectFirst(new Error('WSL2 engine is not running'))
      await first
      await waitFor(() => assert.equal(checkCalls, 2))
    } finally {
      resetAppUpdateStoreForTest()
      api.onAppUpdate = saved.onAppUpdate
      api.appUpdateStatus = saved.appUpdateStatus
      api.telemetryState = saved.telemetryState
      api.checkAppUpdate = saved.checkAppUpdate
      if (hadTauri) w.__TAURI_INTERNALS__ = prevTauri
      else delete w.__TAURI_INTERNALS__
      resetWinEngineStoreForTests()
    }
  })
})

describe('isSafeAppReleaseUrl', () => {
  it('accepts only official anclav GitHub Release HTTPS URLs', () => {
    assert.equal(isSafeAppReleaseUrl('https://github.com/anclav-dev/anclav/releases/tag/v0.2.0'), true)
    assert.equal(isSafeAppReleaseUrl('https://github.com/anclav-dev/anclav/releases/tag/v0.2.0-rc.1+build.1'), true)
    for (const bad of [
      '',
      'https://github.com/anclav-dev/anclav/releases/',
      'https://github.com/anclav-dev/anclav/releases/.',
      'https://github.com/anclav-dev/anclav/releases//tag/v1',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0/',
      'https://github.com/anclav-dev/anclav/releases/%2e%2e/issues',
      'https://github.com/anclav-dev/anclav/releases/.%2e/issues',
      'https://github.com/anclav-dev/anclav/releases/tag%2fv0.2.0',
      'https://github.com/anclav-dev/anclav/releases/@evil.com',
      'http://github.com/anclav-dev/anclav/releases/tag/v0.2.0',
      'https://github.com/other/anclav/releases/tag/v0.2.0',
      'https://github.com@evil.com/anclav-dev/anclav/releases/tag/v0.2.0',
      'https://github.com/anclav-dev/anclav/releases/../issues',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0?x=1',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0#frag',
      'javascript:alert(1)',
    ]) {
      assert.equal(isSafeAppReleaseUrl(bad), false, `expected rejection: ${bad}`)
    }
  })
})
