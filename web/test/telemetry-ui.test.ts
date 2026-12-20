/* Privacy-first opt-in telemetry UI (`TelemetryPrompt`, `TelemetryRow`,
   `TelemetryPreviewDialog`) and 1-click redacted error reporting
   (`FailureNote` + `ErrorReportDialog`). */
import { strict as assert } from 'node:assert'
import { after, afterEach, before, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StarPrompt } from '../src/app/StarPrompt.tsx'
import { resetSessionPromptsForTest } from '../src/app/star-prompt-model.ts'
import { TelemetryPrompt } from '../src/app/TelemetryPrompt.tsx'
import { TelemetryRow } from '../src/features/settings/components/TelemetryRow.tsx'
import {
  api, CoreError, type AppUpdateCheck, type ErrorReportPreview, type TelemetryView,
} from '../src/shared/api.ts'
import { checkAppUpdate, resetAppUpdateStoreForTest } from '../src/shared/app-update-store.ts'
import { STORAGE_KEYS, readStored, removeStored, writeStored } from '../src/shared/storage.ts'
import { publishTelemetryState } from '../src/shared/telemetry-store.ts'
import { FailureNote } from '../src/shared/ui/failure-note.tsx'
import { TelemetryPreviewDialog } from '../src/shared/ui/TelemetryPreviewDialog.tsx'
import { publishWinEngineReadiness, resetWinEngineStoreForTests } from '../src/shared/win-engine-store.ts'

// Without IntersectionObserver, `NearView` mounts every code block in happy-dom.
const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

const samplePreview = (installId: string | null) => JSON.stringify({
  schema: 1, installId, appVersion: '0.3.9', os: 'macos', arch: 'aarch64', profileCount: 2,
}, null, 2)
const SAMPLE_PREVIEW_OFF = samplePreview(null)
const SAMPLE_PREVIEW_ON = samplePreview('11111111-1111-4111-8111-111111111111')
const SAMPLE_PREVIEW_ROTATED = samplePreview('22222222-2222-4222-8222-222222222222')

function makeTelemetryView(overrides: Partial<TelemetryView> = {}): TelemetryView {
  return {
    enabled: false, asked: false, envDisabled: false, installId: null,
    endpoint: 'https://telemetry.anclav.sh/v1/ping', previewJson: SAMPLE_PREVIEW_OFF,
    ...overrides,
  }
}

const savedApi = {
  telemetryState: api.telemetryState, setTelemetry: api.setTelemetry, resetTelemetryId: api.resetTelemetryId,
  buildErrorReport: api.buildErrorReport, sendErrorReport: api.sendErrorReport, clipboardWrite: api.clipboardWrite,
}
const savedHasFocus = document.hasFocus

afterEach(() => {
  Object.assign(api, savedApi)
  document.hasFocus = savedHasFocus
  removeStored(STORAGE_KEYS.appLaunches)
  removeStored(STORAGE_KEYS.appLaunchRecorded)
  removeStored(STORAGE_KEYS.starPromptDismissed)
  resetSessionPromptsForTest()
  resetAppUpdateStoreForTest()
  resetWinEngineStoreForTests()
})

describe('TelemetryPrompt opt-in flow', () => {
  it('opens JSON preview, ignores Escape over dialog, and permanently disables on Don\'t show again', async () => {
    document.hasFocus = () => true
    const calls: [boolean, boolean][] = []
    api.telemetryState = async () => makeTelemetryView()
    api.setTelemetry = async (enabled, asked) => {
      calls.push([enabled, asked])
      return makeTelemetryView({ enabled, asked })
    }

    renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    assert.ok(await screen.findByText('Help improve anclav?'))
    assert.ok(screen.getByText('Optional anonymous statistics. Off by default — never collects code, paths, keys, or IP.'))
    assert.equal(screen.queryByRole('checkbox'), null)

    await userClick(screen.getByRole('button', { name: 'Show JSON' }))
    const dialog = await screen.findByRole('dialog')
    assert.ok(dialog.textContent?.includes('https://telemetry.anclav.sh/v1/ping'))
    assert.ok(dialog.textContent?.includes('"appVersion": "0.3.9"'))
    assert.equal(screen.queryByRole('button', { name: 'Reset anonymous ID' }), null)

    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.equal(calls.length, 0)
    await userClick(screen.getAllByRole('button', { name: 'Close' }).at(-1)!)
    await waitFor(() => assert.equal(screen.queryByRole('dialog'), null))

    await userClick(screen.getByRole('button', { name: "Don't show again" }))
    await waitFor(() => assert.deepEqual(calls, [[false, true]]))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
  })

  it('calls setTelemetry(true, true) on Enable and snoozes via Later, ×, and Escape without calling setTelemetry', async () => {
    document.hasFocus = () => true
    const calls: [boolean, boolean][] = []
    api.telemetryState = async () => makeTelemetryView()
    api.setTelemetry = async (enabled, asked) => {
      calls.push([enabled, asked])
      return makeTelemetryView({ enabled, asked, installId: '11111111-1111-4111-8111-111111111111', previewJson: SAMPLE_PREVIEW_ON })
    }

    // Later, ×, and Escape snooze for the current session only (no setTelemetry call) and reappear on next session.
    const v1 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    assert.ok(await screen.findByText('Help improve anclav?'))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    assert.equal(calls.length, 0)
    v1.unmount()

    resetSessionPromptsForTest()
    const v2 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    assert.ok(await screen.findByText('Help improve anclav?'))
    await userClick(screen.getByRole('button', { name: 'Close' }))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    assert.equal(calls.length, 0)
    v2.unmount()

    resetSessionPromptsForTest()
    const v3 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    assert.ok(await screen.findByText('Help improve anclav?'))
    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    assert.equal(calls.length, 0)
    v3.unmount()

    resetSessionPromptsForTest()
    const v4 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    assert.ok(await screen.findByText('Help improve anclav?'))
    await userClick(screen.getByRole('button', { name: 'Enable' }))
    await waitFor(() => assert.deepEqual(calls, [[true, true]]))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    v4.unmount()

    resetSessionPromptsForTest()
    api.telemetryState = async () => makeTelemetryView({ envDisabled: true })
    const v5 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    await new Promise(r => setTimeout(r, 40))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    v5.unmount()
  })

  it('enforces session pacing: launch 1 none, launch 2 telemetry only, launch 3 max 1 prompt per session', async () => {
    document.hasFocus = () => true
    api.telemetryState = async () => makeTelemetryView()

    // Session 1: neither TelemetryPrompt nor StarPrompt shows; both share launch count 1.
    const s1 = renderUi(h('div', null, h(StarPrompt, { idleMs: 25, pollMs: 10 }), h(TelemetryPrompt, { delayMs: 25, pollMs: 10 })))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(readStored(STORAGE_KEYS.appLaunches), '1')
    assert.equal(screen.queryByText('Help improve anclav?'), null, 'launch 1 shows no telemetry prompt')
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'launch 1 shows no star prompt')
    s1.unmount()

    // Session 2: TelemetryPrompt appears after calm idle (activity resets timer); StarPrompt stays hidden.
    removeStored(STORAGE_KEYS.appLaunchRecorded)
    resetSessionPromptsForTest()
    const s2 = renderUi(h('div', null, h(StarPrompt, { idleMs: 35, pollMs: 15 }), h(TelemetryPrompt, { delayMs: 35, pollMs: 15 })))
    assert.equal(readStored(STORAGE_KEYS.appLaunches), '2')
    await new Promise(r => setTimeout(r, 15))
    window.dispatchEvent(new Event('pointerdown'))
    await new Promise(r => setTimeout(r, 15))
    assert.equal(screen.queryByText('Help improve anclav?'), null, 'activity must reset idle timer')
    assert.ok(await screen.findByText('Help improve anclav?'))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'StarPrompt waits for launch 3')
    s2.unmount()

    // Session 3 (telemetry still unanswered): TelemetryPrompt claims the single session slot; StarPrompt waits.
    removeStored(STORAGE_KEYS.appLaunchRecorded)
    writeStored(STORAGE_KEYS.starPromptStarts, '4')
    resetSessionPromptsForTest()
    const s3a = renderUi(h('div', null, h(TelemetryPrompt, { delayMs: 15, pollMs: 10 }), h(StarPrompt, { idleMs: 35, pollMs: 10, minAgeMs: 0 })))
    assert.equal(readStored(STORAGE_KEYS.appLaunches), '3')
    assert.ok(await screen.findByText('Help improve anclav?'))
    await new Promise(r => setTimeout(r, 55))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'max 1 prompt per session while telemetry claimed slot')
    s3a.unmount()

    // Next session after telemetry is answered: StarPrompt claims the slot cleanly.
    writeStored(STORAGE_KEYS.appLaunches, '3')
    writeStored(STORAGE_KEYS.appLaunchRecorded, '1')
    writeStored(STORAGE_KEYS.starPromptStarts, '4')
    resetSessionPromptsForTest()
    api.telemetryState = async () => makeTelemetryView({ asked: true })
    const s3b = renderUi(h('div', null, h(TelemetryPrompt, { delayMs: 15, pollMs: 10 }), h(StarPrompt, { idleMs: 20, pollMs: 10, minAgeMs: 0 })))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    s3b.unmount()
  })

  it('suppresses during [data-onboarding], aborts on re-fetched asked: true, and ignores stale initial fetch', async () => {
    document.hasFocus = () => true
    let reads = 0
    api.telemetryState = async () => { reads += 1; return makeTelemetryView({ asked: reads >= 2 }) }
    const v1 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    await new Promise(r => setTimeout(r, 50))
    assert.ok(reads >= 2)
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    v1.unmount()

    const onboarding = document.createElement('div')
    onboarding.setAttribute('data-onboarding', '')
    document.body.appendChild(onboarding)
    try {
      resetSessionPromptsForTest()
      api.telemetryState = async () => makeTelemetryView()
      const v2 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
      await new Promise(r => setTimeout(r, 45))
      assert.equal(screen.queryByText('Help improve anclav?'), null, 'must stay hidden during onboarding')
      onboarding.remove()
      assert.ok(await screen.findByText('Help improve anclav?'))
      await act(async () => { publishTelemetryState(makeTelemetryView({ enabled: true, asked: true })) })
      await waitFor(() => assert.equal(screen.queryByText('Help improve anclav?'), null))
      v2.unmount()
    } finally {
      onboarding.remove()
    }

    resetSessionPromptsForTest()
    let resolveInitial!: (v: TelemetryView) => void
    api.telemetryState = () => new Promise<TelemetryView>(r => { resolveInitial = r })
    const v3 = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    await act(async () => { publishTelemetryState(makeTelemetryView({ enabled: false, asked: true })) })
    await act(async () => { resolveInitial(makeTelemetryView({ enabled: false, asked: false })) })
    await new Promise(r => setTimeout(r, 45))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    v3.unmount()
  })

  it('retries telemetryState after cold-start failure when Windows engine transitions from checking to ready', async () => {
    document.hasFocus = () => true
    let calls = 0
    api.telemetryState = async () => {
      calls += 1
      if (calls === 1) throw new Error('WSL2 engine is not running')
      return makeTelemetryView()
    }
    publishWinEngineReadiness({ state: 'checking' })
    const v = renderUi(h(TelemetryPrompt, { delayMs: 15, pollMs: 10, minLaunches: 1 }))
    await waitFor(() => assert.equal(calls, 1))
    assert.equal(screen.queryByText('Help improve anclav?'), null)
    await act(async () => {
      publishWinEngineReadiness({
        state: 'ready',
        probe: {
          arch: 'x86_64', kernel: '6.6.87-microsoft-standard-WSL2', cpu_virt: 'intel_vmx',
          kvm: 'read_write', fuse_rw: true, interop_blocked: true, engine_version: '0.3.9',
        },
      })
    })
    assert.ok(await screen.findByText('Help improve anclav?'))
    assert.ok(calls >= 2)
    v.unmount()
  })
})

describe('TelemetryPreviewDialog pretty-printed CodeLines and Copy JSON', () => {
  it('pretty-prints minified JSON via CodeLines, highlights tokens, copies formatted JSON, and falls back on invalid JSON', async () => {
    const minified = '{"schema":1,"appVersion":"0.3.9","os":"macos"}'
    const expected = JSON.stringify(JSON.parse(minified), null, 2)
    const copied: string[] = []
    api.clipboardWrite = async text => { copied.push(text) }

    const view = renderUi(h(TelemetryPreviewDialog, { open: true, view: makeTelemetryView({ previewJson: minified }), onClose: () => {} }))
    const preview = await waitFor(() => {
      const el = document.querySelector('[data-slot="telemetry-json-preview"]')
      assert.ok(el)
      return el
    })
    assert.deepEqual([...preview.querySelectorAll('span[aria-hidden]')].map(el => el.textContent), ['1', '2', '3', '4', '5'])
    assert.deepEqual([...preview.querySelectorAll('span.whitespace-pre-wrap')].map(el => el.textContent), expected.split('\n'))
    await waitFor(() => assert.ok(preview.querySelector('span[style*="color"]')))

    await userClick(screen.getByRole('button', { name: 'Copy JSON' }))
    await waitFor(() => assert.deepEqual(copied, [expected]))
    view.unmount()

    renderUi(h(TelemetryPreviewDialog, { open: true, view: makeTelemetryView({ previewJson: 'not valid json' }), onClose: () => {} }))
    await waitFor(() => assert.ok(document.querySelector('[data-slot="telemetry-json-preview"]')?.textContent?.includes('not valid json')))
  })
})

describe('TelemetryRow in Settings', () => {
  it('disables the switch and explains env override when envDisabled is true', async () => {
    let toggled = 0
    api.telemetryState = async () => makeTelemetryView({ enabled: true, asked: true, envDisabled: true })
    api.setTelemetry = async () => { toggled += 1; return makeTelemetryView({ envDisabled: true }) }

    renderUi(h(TelemetryRow))
    const sw = await screen.findByRole('switch', { name: 'Anonymous usage statistics' })
    assert.equal(sw.getAttribute('aria-checked'), 'false')
    assert.ok(sw.hasAttribute('disabled') || sw.getAttribute('aria-disabled') === 'true')
    assert.ok(screen.getByText(/DO_NOT_TRACK/))
    assert.equal(toggled, 0)
  })

  it('toggles setTelemetry and supports Reset anonymous ID inside View JSON dialog', async () => {
    const toggleCalls: [boolean, boolean][] = []
    let resetCalls = 0
    api.telemetryState = async () => makeTelemetryView({ enabled: false, asked: true })
    api.setTelemetry = async (enabled, asked) => {
      toggleCalls.push([enabled, asked])
      return makeTelemetryView({
        enabled, asked, installId: enabled ? '11111111-1111-4111-8111-111111111111' : null,
        previewJson: enabled ? SAMPLE_PREVIEW_ON : SAMPLE_PREVIEW_OFF,
      })
    }
    api.resetTelemetryId = async () => {
      resetCalls += 1
      return makeTelemetryView({
        enabled: true, asked: true, installId: '22222222-2222-4222-8222-222222222222', previewJson: SAMPLE_PREVIEW_ROTATED,
      })
    }

    renderUi(h(TelemetryRow))
    const sw = await screen.findByRole('switch', { name: 'Anonymous usage statistics' })
    assert.equal(sw.getAttribute('aria-checked'), 'false')

    await userClick(sw)
    await waitFor(() => assert.deepEqual(toggleCalls, [[true, true]]))
    await waitFor(() => assert.equal(sw.getAttribute('aria-checked'), 'true'))

    await userClick(screen.getByRole('button', { name: 'View JSON' }))
    const dialog = await screen.findByRole('dialog')
    assert.ok(dialog.textContent?.includes('11111111-1111-4111-8111-111111111111'))

    await userClick(screen.getByRole('button', { name: 'Reset anonymous ID' }))
    await waitFor(() => assert.equal(resetCalls, 1))
    await waitFor(() => assert.ok(dialog.textContent?.includes('22222222-2222-4222-8222-222222222222')))
  })
})

describe('FailureNote 1-click redacted ErrorReportDialog', () => {
  it('lazy-loads buildErrorReport on Report…, displays redacted JSON, and submits via sendErrorReport', async () => {
    const builtArgs: [string | null, string, string | null][] = []
    const sentPayloads: string[] = []
    const redacted: ErrorReportPreview = {
      endpoint: 'https://telemetry.anclav.sh/v1/error',
      json: JSON.stringify({ code: 'machineFailed', message: 'The machine did not start.', detail: 'failed reading /<user>/secret.key from <ip>' }, null, 2),
    }
    api.buildErrorReport = async (code, message, detail) => { builtArgs.push([code, message, detail]); return redacted }
    api.sendErrorReport = async json => { sentPayloads.push(json) }

    const err = new CoreError({ kind: 'failed', code: 'machineFailed', params: { detail: 'failed reading /Users/alice/secret.key from 10.0.0.42' } })
    renderUi(h(FailureNote, { error: err }))
    assert.equal(builtArgs.length, 0, 'buildErrorReport must not run before user clicks Report…')
    assert.ok(screen.getByRole('button', { name: 'Copy details' }))

    await userClick(screen.getByRole('button', { name: 'Report…' }))
    const dialog = await screen.findByRole('dialog')
    await waitFor(() => assert.equal(builtArgs.length, 1))
    assert.equal(builtArgs[0][0], 'machineFailed')
    assert.equal(builtArgs[0][2], 'failed reading /Users/alice/secret.key from 10.0.0.42')
    assert.ok(dialog.textContent?.includes('/<user>/secret.key'))
    assert.ok(!dialog.textContent?.includes('/Users/alice'))

    await userClick(screen.getByRole('button', { name: 'Send report' }))
    await waitFor(() => assert.deepEqual(sentPayloads, [redacted.json]))
    await waitFor(() => assert.ok(screen.queryByRole('dialog', { name: 'Report issue' }) === null))
    assert.ok(await screen.findByText('Error report sent'))
  })

  it('hides Report… when error has no detail and keeps dialog open with inline error if offline', async () => {
    const noDetailErr = new CoreError({ kind: 'failed', code: 'machineFailed' })
    const v1 = renderUi(h(FailureNote, { error: noDetailErr }))
    assert.equal(screen.queryByRole('button', { name: 'Report…' }), null)
    v1.unmount()

    api.buildErrorReport = async () => ({ endpoint: 'https://telemetry.anclav.sh/v1/error', json: '{"code":"internal"}' })
    api.sendErrorReport = async () => { throw new Error('offline: network unreachable') }

    const withDetail = new CoreError({ kind: 'failed', code: 'internal', params: { detail: 'panic at line 1' } })
    renderUi(h(FailureNote, { error: withDetail }))
    await userClick(screen.getByRole('button', { name: 'Report…' }))
    await screen.findByText('{"code":"internal"}')

    await userClick(screen.getByRole('button', { name: 'Send report' }))
    assert.ok(await screen.findByText('offline: network unreachable'))
    assert.ok(screen.getByRole('dialog', { name: 'Report issue' }), 'dialog stays open so user can copy JSON or retry')
  })
})

describe('app-update-store DO_NOT_TRACK / ANCLAV_NO_TELEMETRY suppression', () => {
  it('suppresses silent background update checks when envDisabled is true while manual checks still run', async () => {
    const sample: AppUpdateCheck = {
      currentVersion: '0.3.9', latestVersion: '0.4.0', updateAvailable: true,
      releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.4.0',
    }
    let checks = 0
    api.telemetryState = async () => makeTelemetryView({ envDisabled: true })
    const checkFn = async () => { checks += 1; return sample }

    assert.equal(await checkAppUpdate({ silent: true, background: true, checkFn }), null)
    assert.equal(checks, 0, 'background check must be suppressed under envDisabled')
    assert.deepEqual(await checkAppUpdate({ checkFn }), sample)
    assert.equal(checks, 1, 'explicit manual check must still run')
  })
})
