/* Startup guest-image update check store and SidebarImageUpdateButton UI states. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { SidebarImageUpdateButton, SidebarImageUpdateRailButton } from '../src/app/SidebarImageUpdateButton.tsx'
import { SystemImageUpdateRow } from '../src/features/settings/components/SystemImageUpdateRow.tsx'
import { api, type ImageDownload, type ImageOffer } from '../src/shared/api.ts'
import {
  cancelDownload,
  checkImageUpdateNow,
  dismiss,
  initImageUpdateCheck,
  resetImageUpdateStoreForTest,
  setAutoUpdateImages,
  startDownload,
  useImageUpdate,
} from '../src/shared/image-update-store.ts'
import { STORAGE_KEYS, type StorageLike } from '../src/shared/storage.ts'
import { publishWinEngineReadiness, resetWinEngineStoreForTests } from '../src/shared/win-engine-store.ts'

function memoryStorage(initial: Record<string, string> = {}): StorageLike {
  const map = new Map(Object.entries(initial))
  return {
    getItem: k => map.get(k) ?? null,
    setItem: (k, v) => { map.set(k, v) },
    removeItem: k => { map.delete(k) },
  }
}

const OFFER_UPDATE: ImageOffer = {
  current: 'debian-13-20261202t094119z',
  state: 'available',
  image: 'debian-13-20261215t120000z',
  bytes: 420_000_000,
  download: null,
}

function Probe() {
  const { state } = useImageUpdate()
  return h('pre', { 'data-testid': 'probe' }, JSON.stringify(state))
}

describe('image-update-store', () => {
  afterEach(() => resetImageUpdateStoreForTest())

  it('checks once per session and stays hidden when no local image is installed', async () => {
    const storage = memoryStorage()
    let calls = 0
    const noLocal: ImageOffer = { ...OFFER_UPDATE, current: null }
    await initImageUpdateCheck({ storage, offerFn: async () => { calls += 1; return noLocal } })
    await initImageUpdateCheck({ storage, offerFn: async () => { calls += 1; return OFFER_UPDATE } })
    assert.equal(calls, 1, 'must run at most one manifest check per session')

    renderUi(h(Probe))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), { phase: 'idle' })
  })

  it('respects the automatic updates toggle when disabled', async () => {
    const storage = memoryStorage({ [STORAGE_KEYS.autoUpdate.name]: '0' })
    let calls = 0
    await initImageUpdateCheck({ storage, offerFn: async () => { calls += 1; return OFFER_UPDATE } })
    assert.equal(calls, 0)
  })

  it('dismisses per imageId and resurfaces when a newer imageId ships', async () => {
    const storage = memoryStorage()
    await initImageUpdateCheck({ storage, offerFn: async () => OFFER_UPDATE })
    const view1 = renderUi(h(Probe))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), {
      phase: 'available',
      imageId: OFFER_UPDATE.image,
      bytes: OFFER_UPDATE.bytes,
    })

    act(() => dismiss())
    assert.equal(storage.getItem(STORAGE_KEYS.imageUpdateDismissed.name), OFFER_UPDATE.image)
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), { phase: 'idle' })
    view1.unmount()

    // Same imageId on next startup remains dismissed.
    resetImageUpdateStoreForTest(undefined, { storage })
    await initImageUpdateCheck({ storage, offerFn: async () => OFFER_UPDATE })
    const view2 = renderUi(h(Probe))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), { phase: 'idle' })
    view2.unmount()

    // Newer imageId resurfaces cleanly.
    const newer: ImageOffer = { ...OFFER_UPDATE, image: 'debian-13-20261220t080000z', bytes: 430_000_000 }
    resetImageUpdateStoreForTest(undefined, { storage })
    await initImageUpdateCheck({ storage, offerFn: async () => newer })
    renderUi(h(Probe))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), {
      phase: 'available',
      imageId: newer.image,
      bytes: newer.bytes,
    })
  })

  it('tracks live download progress, cancel, and completion events without auto-downloading', async () => {
    const storage = memoryStorage()
    const listeners = new Set<(d: ImageDownload) => void>()
    let started = 0
    let cancelled = 0
    const emit = (d: ImageDownload) => { for (const l of listeners) l(d) }

    await initImageUpdateCheck({
      storage,
      offerFn: async () => OFFER_UPDATE,
      onDownload: l => { listeners.add(l); return () => { listeners.delete(l) } },
      downloadFn: async () => { started += 1 },
      cancelFn: async () => { cancelled += 1; emit({ state: 'cancelled' }) },
    })
    assert.equal(started, 0, 'startup check must never start a download automatically')

    renderUi(h(Probe))
    await act(async () => { await startDownload() })
    assert.equal(started, 1)

    act(() => emit({ state: 'running', step: 'download', done: 210_000_000, total: 420_000_000 }))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), {
      phase: 'downloading',
      imageId: OFFER_UPDATE.image,
      bytes: OFFER_UPDATE.bytes,
      step: 'download',
      done: 210_000_000,
      total: 420_000_000,
    })

    await act(async () => { await cancelDownload() })
    assert.equal(cancelled, 1)
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), {
      phase: 'cancelled',
      imageId: OFFER_UPDATE.image,
      bytes: OFFER_UPDATE.bytes,
    })

    await act(async () => { await startDownload() })
    assert.equal(started, 2)
    act(() => emit({ state: 'running', step: 'check', done: 420_000_000, total: 420_000_000 }))
    assert.equal(JSON.parse(screen.getByTestId('probe').textContent ?? '').step, 'check')

    act(() => emit({ state: 'done', image: OFFER_UPDATE.image! }))
    assert.deepEqual(JSON.parse(screen.getByTestId('probe').textContent ?? ''), { phase: 'idle' })
  })

  it('auto-downloads once per offered imageId when autoDownload / setAutoUpdateImages is enabled', async () => {
    const storage = memoryStorage()
    let started = 0
    await initImageUpdateCheck({
      storage,
      autoDownload: true,
      offerFn: async () => OFFER_UPDATE,
      onDownload: () => () => {},
      downloadFn: async () => { started += 1 },
    })
    assert.equal(started, 1, 'autoDownload kicks off startDownload once for the offered image')
    act(() => setAutoUpdateImages(true))
    assert.equal(started, 1, 'does not trigger a duplicate auto-download for the same imageId')
  })

  it('re-triggers startup check when Windows engine becomes runnable mid-flight', async () => {
    const saved = {
      appSettings: api.appSettings,
      imageOffer: api.imageOffer,
    }
    const w = window as { __TAURI_INTERNALS__?: unknown }
    const hadTauri = '__TAURI_INTERNALS__' in w
    const prevTauri = w.__TAURI_INTERNALS__
    w.__TAURI_INTERNALS__ = {}

    let offerCalls = 0
    let rejectFirst!: (err: Error) => void
    resetImageUpdateStoreForTest(undefined, { onDownload: () => () => {} })
    api.appSettings = async () => { throw new Error('WSL2 engine is not running') }
    api.imageOffer = () => {
      offerCalls += 1
      if (offerCalls === 1) {
        return new Promise<ImageOffer>((_, reject) => { rejectFirst = reject })
      }
      return Promise.resolve({ current: OFFER_UPDATE.current, state: 'upToDate', image: null, bytes: null, download: null })
    }

    try {
      const first = initImageUpdateCheck()
      await waitFor(() => assert.equal(offerCalls, 1))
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
      await waitFor(() => assert.equal(offerCalls, 2))
    } finally {
      resetImageUpdateStoreForTest()
      api.appSettings = saved.appSettings
      api.imageOffer = saved.imageOffer
      if (hadTauri) w.__TAURI_INTERNALS__ = prevTauri
      else delete w.__TAURI_INTERNALS__
      resetWinEngineStoreForTests()
    }
  })
})

describe('SidebarImageUpdateButton', () => {
  afterEach(() => resetImageUpdateStoreForTest())

  it('stays hidden when idle, opens popover when available, and hides on Later', async () => {
    const empty = renderUi(h(SidebarImageUpdateButton))
    assert.equal(empty.container.textContent, '')
    empty.unmount()

    const storage = memoryStorage()
    resetImageUpdateStoreForTest(
      { phase: 'available', imageId: OFFER_UPDATE.image!, bytes: OFFER_UPDATE.bytes },
      { storage },
    )
    renderUi(h(SidebarImageUpdateButton))
    const trigger = screen.getByRole('button', { name: /System image update/ })
    await userClick(trigger)
    await waitFor(() => assert.ok(screen.getByText(/Your files, cookies, and settings stay intact/)))
    assert.ok(screen.getByRole('button', { name: 'Download image' }))

    await userClick(screen.getByRole('button', { name: 'Later' }))
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: /System image update/ }), null))
  })

  it('renders downloading progress bar, verifying/installing steps, and failed retry', async () => {
    let cancelCalls = 0
    resetImageUpdateStoreForTest(
      { phase: 'downloading', imageId: OFFER_UPDATE.image!, bytes: 400_000_000, step: 'download', done: 100_000_000, total: 400_000_000 },
      { cancelFn: async () => { cancelCalls += 1 } },
    )
    const dl = renderUi(h(SidebarImageUpdateButton))
    assert.equal(screen.getByRole('progressbar').getAttribute('aria-valuenow'), '25')
    await userClick(screen.getByRole('button', { name: 'Cancel download' }))
    assert.equal(cancelCalls, 1)
    dl.unmount()

    resetImageUpdateStoreForTest({
      phase: 'downloading', imageId: OFFER_UPDATE.image!, bytes: 400_000_000, step: 'check', done: 400_000_000, total: 400_000_000,
    })
    const check = renderUi(h(SidebarImageUpdateButton))
    assert.ok(screen.getByText('Verifying image…'))
    check.unmount()

    resetImageUpdateStoreForTest({
      phase: 'failed',
      imageId: OFFER_UPDATE.image!,
      bytes: 400_000_000,
      error: new Error('network error'),
    })
    renderUi(h(SidebarImageUpdateButton))
    assert.ok(screen.getByText('Image update failed'))
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
  })

  it('shows the failed alert icon on the folded sidebar rail and unfolds on click', async () => {
    let unfolded = 0
    resetImageUpdateStoreForTest({
      phase: 'failed',
      imageId: OFFER_UPDATE.image!,
      bytes: 400_000_000,
      error: new Error('network error'),
    })
    renderUi(h(SidebarImageUpdateRailButton, { onUnfold: () => { unfolded += 1 } }))
    const btn = screen.getByRole('button', { name: 'Image update failed' })
    await userClick(btn)
    assert.equal(unfolded, 1)
  })
})

describe('checkImageUpdateNow & SystemImageUpdateRow', () => {
  afterEach(() => resetImageUpdateStoreForTest())

  it('runs manual check even when autoUpdate is off and clears prior dismissal', async () => {
    const storage = memoryStorage({
      [STORAGE_KEYS.autoUpdate.name]: '0',
      [STORAGE_KEYS.imageUpdateDismissed.name]: OFFER_UPDATE.image!,
    })
    await checkImageUpdateNow({ storage, offerFn: async () => OFFER_UPDATE })
    assert.equal(storage.getItem(STORAGE_KEYS.imageUpdateDismissed.name), null)

    renderUi(h(SystemImageUpdateRow, { currentImageId: OFFER_UPDATE.current }))
    assert.ok(screen.getByText(OFFER_UPDATE.current!))
    assert.ok(screen.getByText(/New system image ready/))
    assert.ok(screen.getByRole('button', { name: 'Download update' }))
  })

  it('shows up-to-date, not-installed, error, and downloading progress states in Settings', async () => {
    const upToDate: ImageOffer = { current: 'debian-13-20261215t120000z', state: 'upToDate', image: null, bytes: null, download: null }
    const view1 = renderUi(h(SystemImageUpdateRow, { currentImageId: upToDate.current, checkOffer: async () => upToDate }))
    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('System image is up to date')))
    view1.unmount()

    resetImageUpdateStoreForTest()
    const notInstalled: ImageOffer = { current: null, state: 'available', image: OFFER_UPDATE.image, bytes: OFFER_UPDATE.bytes, download: null }
    const view2 = renderUi(h(SystemImageUpdateRow, { checkOffer: async () => notInstalled }))
    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Not installed locally')))
    view2.unmount()

    resetImageUpdateStoreForTest()
    const view3 = renderUi(h(SystemImageUpdateRow, {
      currentImageId: OFFER_UPDATE.current,
      checkOffer: async () => { throw new Error('offline manifest') },
    }))
    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.match(screen.getByRole('alert').textContent ?? '', /offline manifest/))
    view3.unmount()

    let cancelCalls = 0
    resetImageUpdateStoreForTest(
      { phase: 'downloading', imageId: OFFER_UPDATE.image!, bytes: 400_000_000, step: 'download', done: 200_000_000, total: 400_000_000 },
      { cancelFn: async () => { cancelCalls += 1 } },
    )
    renderUi(h(SystemImageUpdateRow, { currentImageId: OFFER_UPDATE.current }))
    assert.equal(screen.getByRole('progressbar').getAttribute('aria-valuenow'), '50')
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(cancelCalls, 1)
  })
})
