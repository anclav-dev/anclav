/* Unit tests for Windows desktop platform detection (`platform.ts`),
   unified `isMacPlatform()` (`keybindings.ts`), Windows DPAPI secret store
   wording & read-only settings row, `win-engine-store` runnable transitions,
   `StartGate` centered Carbon blocking screen (`WinEngineCard`), quiet Mode A
   `WinEngineBanner`, cold-start retry resilience, and non-macOS `KeyTranslator`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StartGate } from '../src/app/StartGate.tsx'
import { WinEngineBanner } from '../src/app/WinEngineBanner.tsx'
import { useWinEngineSync } from '../src/app/win-engine-sync.ts'
import { KeyTranslator, type KeyIn } from '../src/features/browser/keys.ts'
import { SecretsSettings } from '../src/features/settings/components/SecretsSections.tsx'
import { api, type SecretStoreView } from '../src/shared/api.ts'
import { initImageUpdateCheck, resetImageUpdateStoreForTest } from '../src/shared/image-update-store.ts'
import { isMacPlatform, shortcutLabel } from '../src/shared/lib/keybindings.ts'
import { desktopPlatform } from '../src/shared/lib/platform.ts'
import { installCommand, storeErrorWords, storeName } from '../src/shared/secret-store-words.ts'
import type { EngineProbe, WslReadiness } from '../src/shared/win-bridge.ts'
import {
  getWinEngineEventSeq, getWinEngineReadiness, isWinEngineRunnable, onWinEngineBecameRunnable,
  publishWinEngineReadiness, publishWinEngineReadinessIfUnchanged, resetWinEngineStoreForTests,
} from '../src/shared/win-engine-store.ts'

const WIN_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0'
const LINUX_UA = 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15'
const MAC_UA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Safari/605.1.15'

const READY_PROBE: EngineProbe = {
  arch: 'x86_64', kernel: '6.6.87-microsoft-standard-WSL2', cpu_virt: 'intel_vmx',
  kvm: 'read_write', fuse_rw: true, interop_blocked: true, engine_version: '0.3.9',
}

const savedListProfiles = api.listProfiles
const savedSecretStore = api.secretStore
const savedWinEngineStatus = api.winEngineStatus
const savedOnWinEngineStatus = api.onWinEngineStatus

function withUserAgent<T>(ua: string, fn: () => T): T {
  const prev = Object.getOwnPropertyDescriptor(navigator, 'userAgent')
  Object.defineProperty(navigator, 'userAgent', { value: ua, configurable: true })
  try {
    return fn()
  } finally {
    if (prev) Object.defineProperty(navigator, 'userAgent', prev)
    else delete (navigator as { userAgent?: string }).userAgent
  }
}

afterEach(() => {
  api.listProfiles = savedListProfiles
  api.secretStore = savedSecretStore
  api.winEngineStatus = savedWinEngineStatus
  api.onWinEngineStatus = savedOnWinEngineStatus
  resetWinEngineStoreForTests()
  resetImageUpdateStoreForTest()
})

describe('desktopPlatform() and Windows-aware platform helpers', () => {
  it('classifies Windows, Linux, and macOS user agents accurately and unifies isMacPlatform()', () => {
    assert.equal(desktopPlatform(WIN_UA), 'windows')
    assert.equal(desktopPlatform(LINUX_UA), 'linux')
    assert.equal(desktopPlatform(MAC_UA), 'mac')
    assert.equal(desktopPlatform('Mozilla/5.0 (Linux; Android 14; Pixel 8)'), 'mac')
    assert.equal(desktopPlatform(''), 'mac')

    withUserAgent(WIN_UA, () => {
      assert.equal(isMacPlatform(), false)
      assert.equal(shortcutLabel('mod+k', isMacPlatform()), 'Ctrl+K')
    })
    withUserAgent(LINUX_UA, () => {
      assert.equal(isMacPlatform(), false)
      assert.equal(shortcutLabel('mod+k', isMacPlatform()), 'Ctrl+K')
    })
    withUserAgent(MAC_UA, () => {
      assert.equal(isMacPlatform(), true)
      assert.equal(shortcutLabel('mod+k', isMacPlatform()), '⌘K')
    })
  })

  it('uses Windows DPAPI and non-Homebrew wording on Windows', () => {
    withUserAgent(WIN_UA, () => {
      assert.equal(storeName('keychain'), 'Windows DPAPI')
      assert.equal(installCommand('1password'), null)
      assert.equal(installCommand('bitwarden'), 'npm install -g @bitwarden/cli')
      assert.equal(
        storeErrorWords('recoveryKey', { why: 'unsupportedStore' }),
        'Recovery keys are only available when using the local Secret Store.',
      )
    })

    withUserAgent(LINUX_UA, () => {
      assert.equal(storeName('keychain'), 'Secret Service')
    })

    withUserAgent(MAC_UA, () => {
      assert.equal(storeName('keychain'), 'Keychain')
      assert.equal(installCommand('1password'), 'brew install 1password-cli')
    })
  })

  it('renders read-only Windows DPAPI row in Settings -> Secrets without broken toggle', async () => {
    const dpapiView: SecretStoreView = {
      chosen: { kind: 'keychain', onepasswordVault: 'anclav', bitwardenFolder: 'anclav', bitwardenCollection: null },
      stores: [
        { kind: 'keychain', version: null, state: 'ready' },
        { kind: '1password', version: null, state: 'noProgram' },
        { kind: 'bitwarden', version: null, state: 'noProgram' },
      ],
      masterKeyBackend: 'dpapi',
    }
    api.secretStore = async () => dpapiView

    renderUi(h(SecretsSettings))
    assert.ok(await screen.findByText('Managed automatically by Windows DPAPI (no keyfile on disk).'))
    assert.ok(screen.getAllByText('Windows DPAPI').length >= 1)
    assert.equal(screen.queryByRole('button', { name: 'Local key file' }), null)
  })

  it('defaults KeyTranslator to Ctrl clipboard/shell handling on Windows', () => {
    withUserAgent(WIN_UA, () => {
      const tr = new KeyTranslator(true)
      const ev = (key: string, code: string): KeyIn => ({
        key, code, meta: false, alt: false, ctrl: true, shift: false,
      })
      tr.down(ev('Control', 'ControlLeft'))
      assert.equal(tr.down(ev('м', 'KeyV')).paste, true)
      assert.equal(tr.down(ev('с', 'KeyC')).copy, true)
      assert.equal(tr.down(ev('k', 'KeyK')).pass, false)
    })
  })
})

describe('win-engine-store onWinEngineBecameRunnable() & cold-start recovery', () => {
  it('fires only when transitioning from non-runnable into ready or remote_only', () => {
    let calls = 0
    const stop = onWinEngineBecameRunnable(() => { calls += 1 })
    try {
      const ready: WslReadiness = { state: 'ready', probe: READY_PROBE }
      const remoteOnly: WslReadiness = {
        state: 'remote_only',
        probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none' },
        cause: { reason: 'windows_too_old', build: 19045 },
      }

      assert.equal(isWinEngineRunnable(null), false)
      assert.equal(isWinEngineRunnable({ state: 'checking' }), false)
      assert.equal(isWinEngineRunnable(ready), true)
      assert.equal(isWinEngineRunnable(remoteOnly), true)

      publishWinEngineReadiness({ state: 'checking' })
      publishWinEngineReadiness({ state: 'wsl_not_installed' })
      publishWinEngineReadiness({ state: 'locked' })
      publishWinEngineReadiness({ state: 'engine_error', stage: 'daemon_start', detail: 'offline' })
      assert.equal(calls, 0)

      publishWinEngineReadiness(ready)
      assert.equal(calls, 1)
      publishWinEngineReadiness(ready)
      publishWinEngineReadiness(remoteOnly)
      assert.equal(calls, 1)

      publishWinEngineReadiness({ state: 'locked' })
      assert.equal(calls, 1)
      publishWinEngineReadiness(remoteOnly)
      assert.equal(calls, 2)
    } finally {
      stop()
    }
  })

  it('does not permanently lock out initImageUpdateCheck() when cold-start offer fails', async () => {
    let calls = 0
    await initImageUpdateCheck({
      offerFn: async () => {
        calls += 1
        throw new Error('WSL2 engine is not running')
      },
    })
    assert.equal(calls, 1)
    await initImageUpdateCheck({
      offerFn: async () => {
        calls += 1
        return { current: null, state: 'upToDate', image: null, bytes: null, download: null }
      },
    })
    assert.equal(calls, 2, 'must retry after cold-start rejection')
    await initImageUpdateCheck({
      offerFn: async () => {
        calls += 1
        return { current: null, state: 'upToDate', image: null, bytes: null, download: null }
      },
    })
    assert.equal(calls, 2, 'must stop retrying once a check succeeds in session')
  })
})

describe('StartGate and WinEngineBanner on Windows desktop', () => {
  it('shows calm startup status, centered Carbon blocking card for non-runnable states, and auto-reloads on ready', async () => {
    let shouldFail = true
    let listCalls = 0
    api.listProfiles = async () => {
      listCalls += 1
      if (shouldFail) throw new Error('WSL2 engine is not running')
      return []
    }

    const view = renderUi(h(StartGate, { windowsDesktop: true }))

    // Cold start with readiness === null: listProfiles fails, but StartGate stays calm (no error / Retry).
    await waitFor(() => assert.ok(listCalls >= 1))
    assert.ok(await screen.findByText('Starting WSL2 engine…'))
    assert.equal(screen.queryByText('WSL2 engine is not running'), null)
    assert.equal(screen.queryByRole('button', { name: 'Retry' }), null)

    // Still checking -> stays calm.
    await act(async () => { publishWinEngineReadiness({ state: 'checking' }) })
    assert.ok(screen.getByText('Starting WSL2 engine…'))
    assert.equal(screen.queryByRole('button', { name: 'Retry' }), null)

    // Blocking states render the centered Carbon card (never dismissing onto broken skeletons).
    await act(async () => { publishWinEngineReadiness({ state: 'wsl_not_installed' }) })
    assert.ok(view.container.querySelector('[data-win-engine-gate]'))
    assert.ok(screen.getByText('WSL2 is not installed'))
    assert.ok(screen.getByText('wsl --install --no-distribution'))
    assert.ok(screen.getByRole('button', { name: 'Re-check' }))
    assert.equal(view.container.querySelector('[data-slot="alert"]'), null)
    assert.equal(screen.queryByText('WSL2 engine is not running'), null)
    // Expanding details inside the narrow blocking card keeps single-column layout & title tooltips.
    await userClick(screen.getByRole('button', { name: 'System check details' }))
    assert.equal(screen.getByTitle('Not installed').textContent, 'Not installed')
    assert.equal(view.container.querySelector('.sm\\:grid-cols-2'), null)

    await act(async () => { publishWinEngineReadiness({ state: 'locked' }) })
    assert.ok(view.container.querySelector('[data-win-engine-gate]'))
    assert.ok(screen.getByText('anclav is locked'))
    assert.ok(screen.getByRole('button', { name: 'Unlock' }))

    for (const blocked of [
      { state: 'reboot_required', reason: 'hypervisor_not_running' },
      { state: 'wsl_update_required', current_version: '0.65.0' },
      { state: 'engine_not_imported' },
      { state: 'insecure_interop', probe: { ...READY_PROBE, interop_blocked: false } },
      { state: 'engine_error', stage: 'daemon_start', detail: 'failed' },
    ] satisfies WslReadiness[]) {
      await act(async () => { publishWinEngineReadiness(blocked) })
      assert.ok(view.container.querySelector('[data-win-engine-gate]'), `StartGate must show blocking card on ${blocked.state}`)
      assert.equal(screen.queryByText('WSL2 engine is not running'), null, blocked.state)
    }

    // Engine becomes ready -> profiles-store auto-reloads 0 profiles seamlessly without manual Retry.
    shouldFail = false
    const callsBeforeReady = listCalls
    await act(async () => {
      publishWinEngineReadiness({ state: 'ready', probe: READY_PROBE })
    })
    await waitFor(() => assert.ok(listCalls > callsBeforeReady))
    assert.equal(view.container.querySelector('[data-win-engine-gate]'), null)
    assert.equal(screen.queryByRole('status'), null)
    assert.equal(screen.queryByRole('button', { name: 'Retry' }), null)

    // Mid-session lock -> StartGate cleanly overlays the centered unlock card again.
    await act(async () => { publishWinEngineReadiness({ state: 'locked' }) })
    assert.ok(view.container.querySelector('[data-win-engine-gate]'))
    assert.ok(screen.getByRole('button', { name: 'Unlock' }))
  })

  it('renders Mode A quiet Carbon strip in WinEngineBanner for remote_only and nothing for blocking states', async () => {
    const view = renderUi(h(WinEngineBanner))

    await act(async () => { publishWinEngineReadiness({ state: 'wsl_not_installed' }) })
    assert.equal(view.container.textContent, '', 'blocking states are owned by StartGate')

    await act(async () => {
      publishWinEngineReadiness({
        state: 'remote_only',
        probe: { ...READY_PROBE, kvm: 'missing', cpu_virt: 'none' },
        cause: { reason: 'disabled_in_wsl_config' },
      })
    })
    assert.equal(view.container.querySelector('[data-slot="alert"]'), null, 'must never render loud Alert box')
    assert.ok(screen.getByText('Nested virtualization disabled in .wslconfig'))
    assert.equal(screen.queryByText('notepad %USERPROFILE%\\.wslconfig'), null, 'command starts collapsed')

    await userClick(screen.getByRole('button', { name: 'How to fix' }))
    assert.ok(screen.getByText('notepad %USERPROFILE%\\.wslconfig'))
    assert.ok(screen.getByText('/dev/kvm'))
    assert.ok(screen.getByTitle('Unavailable'))
    assert.ok(view.container.querySelector('.sm\\:grid-cols-2'))
  })

  it('surfaces a genuine list_profiles error with Retry once the engine is runnable', async () => {
    let failed = false
    api.listProfiles = async () => {
      failed = true
      throw new Error('corrupt profiles store')
    }
    publishWinEngineReadiness({ state: 'ready', probe: READY_PROBE })
    await waitFor(() => assert.equal(failed, true))
    await act(async () => { await new Promise<void>(resolve => { setTimeout(resolve, 0) }) })

    renderUi(h(StartGate, { windowsDesktop: true }))

    assert.ok(await screen.findByText('corrupt profiles store'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
  })

  const SyncProbe = () => { useWinEngineSync(); return null }
  const flush = () => new Promise<void>(resolve => { setTimeout(resolve, 0) })

  async function withWindowsTauri(fn: () => Promise<void>, internals?: Record<string, unknown>): Promise<void> {
    const g = globalThis as { isTauri?: boolean }
    const w = window as { __TAURI_INTERNALS__?: unknown; __TAURI_EVENT_PLUGIN_INTERNALS__?: unknown }
    const prevTauri = g.isTauri
    const prevUa = Object.getOwnPropertyDescriptor(navigator, 'userAgent')
    g.isTauri = true
    Object.defineProperty(navigator, 'userAgent', { value: WIN_UA, configurable: true })
    if (internals) {
      w.__TAURI_INTERNALS__ = internals
      w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} }
    }
    try { await fn() } finally {
      if (prevTauri === undefined) delete g.isTauri
      else g.isTauri = prevTauri
      if (prevUa) Object.defineProperty(navigator, 'userAgent', prevUa)
      else delete (navigator as { userAgent?: string }).userAgent
      if (internals) { delete w.__TAURI_INTERNALS__; delete w.__TAURI_EVENT_PLUGIN_INTERNALS__ }
    }
  }

  it('ignores a slow out-of-order winEngineStatus() checking reply after a pushed ready event', async () => {
    const order: string[] = []
    let resolveStatus!: (r: WslReadiness) => void
    let pushEvent!: (r: WslReadiness) => void
    api.onWinEngineStatus = listener => { order.push('listen'); pushEvent = listener; return () => { order.push('unlisten') } }
    api.winEngineStatus = () => { order.push('status'); return new Promise<WslReadiness>(r => { resolveStatus = r }) }
    await withWindowsTauri(async () => {
      const view = renderUi(h(SyncProbe))
      try {
        assert.deepEqual(order, ['listen', 'status'])
        const ready: WslReadiness = { state: 'ready', probe: READY_PROBE }
        await act(async () => { pushEvent(ready) })
        assert.deepEqual(getWinEngineReadiness(), ready)
        await act(async () => { resolveStatus({ state: 'checking' }); await Promise.resolve() })
        assert.deepEqual(getWinEngineReadiness(), ready, 'stale checking reply must not overwrite pushed ready event')
      } finally { view.unmount() }
      assert.deepEqual(order, ['listen', 'status', 'unlisten'])
    })
  })

  it('awaits Tauri listen() before winEngineStatus(), drops stale mounts, and preserves in-flight ready events', async () => {
    const order: string[] = []
    let resolveListen!: (eventId: number) => void
    let resolveStatus!: (r: WslReadiness) => void
    let nextId = 0
    let pushTauriEvent!: (e: { payload: WslReadiness }) => void
    const tauriRuntime = {
      transformCallback: (cb: (e: { payload: WslReadiness }) => void) => { pushTauriEvent = cb; return ++nextId },
      invoke: (cmd: string, args?: { event?: string }) => {
        if (cmd === 'plugin:event|listen') {
          assert.equal(args?.event, 'win-engine-status')
          order.push('listen:start')
          return new Promise<number>(r => { resolveListen = r })
        }
        if (cmd === 'plugin:event|unlisten') order.push('unlisten')
        return Promise.resolve(undefined)
      },
    }
    api.winEngineStatus = () => { order.push('status'); return new Promise<WslReadiness>(r => { resolveStatus = r }) }
    await withWindowsTauri(async () => {
      const stale = renderUi(h(SyncProbe))
      assert.deepEqual(order, ['listen:start'], 'must not query winEngineStatus before listen() resolves')
      stale.unmount()
      await act(async () => { resolveListen(1); await flush() })
      assert.deepEqual(order, ['listen:start', 'unlisten'], 'stale mount must unlisten and skip winEngineStatus')

      order.length = 0
      const view = renderUi(h(SyncProbe))
      try {
        assert.deepEqual(order, ['listen:start'])
        await act(async () => { resolveListen(2); await flush() })
        assert.deepEqual(order, ['listen:start', 'status'])
        const ready: WslReadiness = { state: 'ready', probe: READY_PROBE }
        await act(async () => { pushTauriEvent({ payload: ready }) })
        assert.deepEqual(getWinEngineReadiness(), ready)
        await act(async () => { resolveStatus({ state: 'checking' }); await flush() })
        assert.deepEqual(getWinEngineReadiness(), ready, 'stale checking reply must not overwrite Tauri ready event')
        const evSeq = getWinEngineEventSeq()
        const locked: WslReadiness = { state: 'locked' }
        await act(async () => { pushTauriEvent({ payload: locked }) })
        publishWinEngineReadinessIfUnchanged(ready, evSeq)
        assert.deepEqual(getWinEngineReadiness(), locked, 'stale setup reply must not overwrite pushed locked event')
      } finally { view.unmount() }
      await flush()
      assert.deepEqual(order, ['listen:start', 'status', 'unlisten'])
    }, tauriRuntime)
  })
})
