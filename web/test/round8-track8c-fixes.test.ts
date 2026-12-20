/* Regression tests for Round 8 Track 8C Web P2 fixes:
   1. AddModelDialog wipes plaintext key/headers/state on close & blocks close while adding.
   2. BrowserFingerprintTab validates manual geolocation lat, lon without silent Prime Meridian corruption.
   3. BrowserExtensionSection useAddWatch guards cancellation & prevents overlapping polls / duplicate toasts. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { AddModelDialog } from '../src/features/profile/AddModelDialog.tsx'
import {
  BrowserFingerprintTab,
  type BrowserRowsCtx,
} from '../src/features/profile/BrowserFingerprintTab.tsx'
import {
  BrowserExtensionSection,
  type BrowserExtensionOps,
} from '../src/features/settings/components/BrowserExtensionSection.tsx'
import { api, type HarnessesView } from '../src/shared/api.ts'
import type {
  BrowserChange,
  BrowserHostStatus,
  BrowserSettingsView,
  NativeHostStatus,
} from '../src/shared/browser-types.ts'

const EMPTY_HARNESSES: HarnessesView = {
  harnesses: [], providers: [], endpoints: [], variables: [], claudeCode: null,
}

const savedApi = { addEndpoint: api.addEndpoint, fetchModels: api.fetchModels }
afterEach(() => { Object.assign(api, savedApi) })

function makeBrowserView(
  geolocation: BrowserSettingsView['settings']['geolocation'] = 'auto',
): BrowserSettingsView {
  return {
    settings: {
      width: 1280, height: 800, os: 'auto', languages: 'auto', timezone: 'auto', geolocation,
      auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
      webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
      dnt: false, start_pages: [], restore_session: true, theme: 'dark',
      ublock_enabled: false, agent_control: false, addons: [],
    },
    resolved: {
      languages: ['en-US'], timezone: 'UTC', cores: 4, fonts: 20, mics: 1, cams: 0, speakers: 1,
      webgl: null, voices: 0, webrtcIp: null, geoLat: 52.52, geoLon: 13.4,
    },
    findings: [], stale: false, machineRunning: false, browserRunning: false,
    choices: { screens: [[1280, 800]], fontGroups: [], webglPairs: [], machineCores: 4, mediaMax: 2 },
    fonts: null,
  }
}

const VERSION = '0.2.0.41733'

function makeBrowserStatus(id: 'chrome' | 'firefox', working: boolean): NativeHostStatus {
  const isFirefox = id === 'firefox'
  const row: BrowserHostStatus = {
    id, label: isFirefox ? 'Firefox' : 'Google Chrome', kind: id,
    installed: true, validWrapper: true, allowedId: null, present: true,
    seen: working ? { version: VERSION, lately: true, silent: false } : null,
    extensionsPage: isFirefox ? 'about:debugging#/runtime/this-firefox' : 'chrome://extensions',
  }
  return {
    cliReady: true, wrapperInstalled: true, extensionAvailable: true,
    extensionDisplayPath: '~/Library/Application Support/Anclav/browser-extension',
    extensionPath: '/tmp/anclav-ext', firefoxManifestPath: '/tmp/anclav-ext/firefox/manifest.json',
    extensionVersion: VERSION,
    defaultExtensionId: 'cldmgddemipohbgefdbgjdemdgcoedcc',
    defaultFirefoxId: '{3f2a9c1e-7b4d-4e8a-9c21-5d6e7f8a9b0c}',
    allowedIds: [], browsers: [row],
  }
}

function makeExtensionOps(over: Partial<BrowserExtensionOps> = {}): BrowserExtensionOps {
  const status = makeBrowserStatus('chrome', false)
  return {
    nativeHostStatus: () => Promise.resolve(status),
    installNativeHost: () => Promise.resolve(status),
    uninstallNativeHost: () => Promise.resolve(status),
    revealExtensionFolder: () => Promise.resolve(),
    openBrowserExtensions: () => Promise.resolve('page'),
    browserIcons: () => Promise.resolve([]),
    clipboardWrite: () => Promise.resolve(),
    ...over,
  }
}

function AddModelHarness() {
  const [open, setOpen] = useState(true)
  return h('div', null,
    h('button', { type: 'button', onClick: () => setOpen(true) }, 'Reopen dialog'),
    h(AddModelDialog, {
      profileId: 'personal',
      blocked: [],
      open,
      onClose: () => setOpen(false),
      onAdded: () => {},
    }),
  )
}

describe('Round 8 Track 8C: AddModelDialog privacy & in-flight close guard', () => {
  it('wipes plaintext API key, headers, fields, models, failure and reveal state on close/reopen', async () => {
    api.fetchModels = async () => ['deepseek-chat']
    api.addEndpoint = async () => { throw new Error('gateway rejected key') }

    renderUi(h(AddModelHarness))

    await userClick(screen.getByRole('button', { name: 'DeepSeek' }))
    const keyInput = screen.getByLabelText('API key', { selector: 'input' }) as HTMLInputElement
    const headersInput = screen.getByPlaceholderText('X-Gateway-Tenant: team-alpha') as HTMLTextAreaElement
    await act(async () => {
      fireEvent.change(keyInput, { target: { value: 'sk-live-secret-999' } })
      fireEvent.change(headersInput, { target: { value: 'Authorization: Bearer top-secret' } })
    })
    await userClick(screen.getByRole('button', { name: 'Show the API key' }))
    assert.equal(keyInput.type, 'text')

    await userClick(screen.getByRole('button', { name: 'Fetch the list' }))
    await waitFor(() => assert.ok(screen.getByLabelText('Filter the models')))
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.ok(screen.getByText('gateway rejected key')))

    // Close via Cancel, then reopen.
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await userClick(screen.getByRole('button', { name: 'Reopen dialog' }))

    const reopenedName = screen.getByLabelText('Name') as HTMLInputElement
    const reopenedUrl = screen.getByLabelText('URL') as HTMLInputElement
    const reopenedKey = screen.getByLabelText('API key', { selector: 'input' }) as HTMLInputElement
    const reopenedHeaders = screen.getByPlaceholderText('X-Gateway-Tenant: team-alpha') as HTMLTextAreaElement

    assert.equal(reopenedName.value, '')
    assert.equal(reopenedUrl.value, '')
    assert.equal(reopenedKey.value, '', 'plaintext API key wiped on close')
    assert.equal(reopenedKey.type, 'password', 'reveal state reset on close')
    assert.equal(reopenedHeaders.value, '', 'plaintext custom headers wiped on close')
    assert.equal(screen.queryByLabelText('Filter the models'), null, 'fetched models cleared on close')
    assert.equal(screen.queryByText('gateway rejected key'), null, 'prior failure cleared on close')
  })

  it('blocks Cancel/Esc while adding is in flight and ignores late resolution after unmount', async () => {
    let resolveAdd!: (view: HarnessesView) => void
    api.addEndpoint = () => new Promise<HarnessesView>(resolve => { resolveAdd = resolve })
    let closeCalls = 0
    let addedCalls = 0

    const view = renderUi(h(AddModelDialog, {
      profileId: 'work',
      blocked: [],
      open: true,
      onClose: () => { closeCalls += 1 },
      onAdded: () => { addedCalls += 1 },
    }))

    await userClick(screen.getByRole('button', { name: 'Ollama' }))
    await userClick(screen.getByRole('button', { name: 'Add' }))

    const cancelBtn = screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement
    assert.equal(cancelBtn.disabled, true, 'Cancel button disabled while addEndpoint is in flight')

    await userClick(cancelBtn)
    await userClick(screen.getByRole('button', { name: 'Close' }))
    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup)
    await act(async () => {
      fireEvent.keyDown(popup, { key: 'Escape', code: 'Escape', bubbles: true })
      fireEvent.keyDown(document.body, { key: 'Escape', code: 'Escape', bubbles: true })
    })
    assert.equal(closeCalls, 0, 'Cancel/Close/Esc cannot dismiss dialog while adding')

    // Unmount before addEndpoint settles: late completion must be ignored.
    view.unmount()
    await act(async () => { resolveAdd(EMPTY_HARNESSES) })
    assert.equal(addedCalls, 0)
    assert.equal(closeCalls, 0)
  })
})

describe('Round 8 Track 8C: BrowserFingerprintTab geolocation validation', () => {
  it('rejects invalid coordinates in the UI without calling save, and accepts valid coords & empty auto', async () => {
    const saved: BrowserChange[] = []
    function FingerprintHarness() {
      const [view, setView] = useState(() => makeBrowserView('auto'))
      const rows: BrowserRowsCtx = {
        view,
        save: c => {
          saved.push(c)
          if (c.setting === 'geolocation') {
            setView(prev => ({ ...prev, settings: { ...prev.settings, geolocation: c.value } }))
          }
        },
        refused: null,
      }
      return h(BrowserFingerprintTab, { rows, zones: null, tags: null })
    }

    renderUi(h(FingerprintHarness))
    await userClick(screen.getByRole('button', { name: /Advanced fingerprint/ }))
    const geoInput = screen.getByLabelText('Latitude, longitude') as HTMLInputElement

    for (const bad of ['51.5,', ', -0.12', '51.5 -0.12', 'abc, def', '95, 10', '10, 200', '-91, 0', '0, -181', '1, 2, 3']) {
      await act(async () => {
        fireEvent.change(geoInput, { target: { value: bad } })
        fireEvent.blur(geoInput)
      })
      assert.equal(saved.length, 0, `must not call save for "${bad}"`)
      assert.ok(
        screen.getByRole('alert').textContent?.includes('latitude within ±90'),
        `clean validation error shown for "${bad}"`,
      )
    }

    await act(async () => {
      fireEvent.change(geoInput, { target: { value: '51.5074, -0.1278' } })
      fireEvent.blur(geoInput)
    })
    assert.deepEqual(saved, [{ setting: 'geolocation', value: { custom: { lat: 51.5074, lon: -0.1278 } } }])
    assert.equal(screen.queryByRole('alert'), null, 'alert clears on valid save')

    // Clearing the saved custom coordinates resets geolocation to 'auto'.
    await act(async () => {
      fireEvent.change(geoInput, { target: { value: '' } })
      fireEvent.blur(geoInput)
    })
    assert.deepEqual(saved[1], { setting: 'geolocation', value: 'auto' })
  })
})

describe('Round 8 Track 8C: BrowserExtensionSection useAddWatch polling guards', () => {
  it('prevents overlapping concurrent polls when nativeHostStatus is slower than poll interval and avoids duplicate toasts', async () => {
    let inFlight = 0
    let maxConcurrent = 0
    let pollCalls = 0
    let resolveFirst!: (s: NativeHostStatus) => void
    const initial = makeBrowserStatus('chrome', false)

    const ops = makeExtensionOps({
      nativeHostStatus: () => {
        pollCalls += 1
        if (pollCalls === 1) return Promise.resolve(initial)
        inFlight += 1
        maxConcurrent = Math.max(maxConcurrent, inFlight)
        return new Promise<NativeHostStatus>(resolve => {
          resolveFirst = status => {
            inFlight -= 1
            resolve(status)
          }
        })
      },
      installNativeHost: () => Promise.resolve(initial),
    })

    renderUi(h(BrowserExtensionSection, { ops, addWatchMs: 15 }))
    await userClick(await screen.findByRole('button', { name: 'Add to Chrome' }))
    await waitFor(() => assert.equal(pollCalls, 2))

    // Wait across multiple poll intervals while the poll request is still pending.
    await act(() => new Promise<void>(resolve => { setTimeout(resolve, 65) }))
    assert.equal(pollCalls, 2, 'interval ticks are skipped while previous poll is in flight')
    assert.equal(maxConcurrent, 1, 'never runs concurrent overlapping nativeHostStatus calls')

    await act(async () => { resolveFirst(makeBrowserStatus('chrome', true)) })
    await act(() => new Promise<void>(resolve => { setTimeout(resolve, 50) }))
    assert.equal(pollCalls, 2, 'stops polling once extension is working')
    assert.equal(screen.getAllByText('The extension is in Chrome').length, 1, 'single success toast')

    const closeToast = screen.queryByRole('button', { name: 'Close the notification' })
    if (closeToast) await userClick(closeToast)
  })

  it('wiring through BrowserExtensionSection stops polling and ignores late resolution after unmount', async () => {
    let calls = 0
    let resolveSecond!: (s: NativeHostStatus) => void
    const initial = makeBrowserStatus('firefox', false)
    const ops = makeExtensionOps({
      nativeHostStatus: () => {
        calls += 1
        if (calls === 1) return Promise.resolve(initial)
        return new Promise<NativeHostStatus>(resolve => { resolveSecond = resolve })
      },
      installNativeHost: () => Promise.resolve(initial),
    })

    const view = renderUi(h(BrowserExtensionSection, { ops, addWatchMs: 15 }))
    await userClick(await screen.findByRole('button', { name: 'Add to Firefox' }))
    await waitFor(() => assert.equal(calls, 2))

    view.unmount()
    await act(async () => { resolveSecond(makeBrowserStatus('firefox', true)) })
    assert.equal(screen.queryByText('The extension is in Firefox'), null)
  })
})
