/* The browser's window controls (docs/DESIGN.md §17, «Windows and panels»):
   «–» keeps the browser running; in the standalone window «✕» returns the
   browser to the app, still running — it never stops there and never asks;
   in the work area «✕» stops it (its tabs come back at its next start) and
   asks only when the profile's «Restore the last session» is off; «✕» is the
   far-right control. Plus the clipboard bridge the window uses. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { dropProfile, workspaceNow, workspaces } from '../src/app/workspace-mode-store.ts'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'
import { api, type CoreApi } from '../src/shared/api.ts'
import { fieldItems } from '../src/shared/lib/context-menu.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'

describe('browser window controls', () => {
  let saved: Pick<CoreApi, 'browserHide' | 'browserDock' | 'browserOpen' | 'browserState' | 'onBrowserState' | 'onBrowserPage' | 'clipboardWrite'>

  beforeEach(() => {
    saved = {
      browserHide: api.browserHide,
      browserDock: api.browserDock,
      browserOpen: api.browserOpen,
      browserState: api.browserState,
      onBrowserState: api.onBrowserState,
      onBrowserPage: api.onBrowserPage,
      clipboardWrite: api.clipboardWrite,
    }
    api.browserOpen = async () => ({ screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] })
    api.browserState = async () => ({ id: 'client-a', name: 'Client A', run: null, failed: null })
    api.onBrowserState = () => () => {}
    api.onBrowserPage = () => () => {}
  })

  afterEach(() => {
    Object.assign(api, saved)
  })

  it('hides with «–» and returns the browser to the app with «✕» in the standalone BrowserWindow', async () => {
    let hides = 0
    let docks = 0
    api.browserHide = async () => { hides += 1 }
    api.browserDock = async () => { docks += 1 }

    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    const controls = [...document.querySelectorAll('[data-header-control]')].map(el => el.getAttribute('data-header-control'))
    assert.deepEqual(controls, ['minimize', 'close'], '«–» then «✕», nothing after it')
    await userClick(screen.getByRole('button', { name: 'Hide browser (keeps running)' }))
    assert.equal(hides, 1)
    assert.equal(docks, 0)

    const close = screen.getByRole('button', { name: 'Return the browser to the app' })
    assert.equal(close.getAttribute('data-header-control'), 'close')
    await userClick(close)
    await waitFor(() => assert.equal(docks, 1))
    assert.ok(!screen.queryByRole('button', { name: 'Close browser' }), 'the window never stops its browser')
    assert.equal(hides, 1)
  })

  it('keeps one header — the window\'s own title bar — and shows the «✕» hint right under it', async () => {
    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    assert.equal(document.querySelectorAll('[data-browser-window-titlebar]').length, 1)
    const bar = document.querySelector('[data-browser-window-titlebar]') as HTMLElement
    assert.ok(bar.hasAttribute('data-tauri-drag-region'), 'it drags the window')
    const close = within(bar).getByRole('button', { name: 'Return the browser to the app' })
    await act(async () => {
      fireEvent.pointerEnter(close, { pointerType: 'mouse' })
      fireEvent.mouseEnter(close)
      fireEvent.mouseMove(close)
    })
    const popup = await waitFor(() => {
      const el = document.querySelector('[data-slot="tooltip-popup"][data-open]')
      assert.ok(el)
      return el as HTMLElement
    }, { timeout: 2000 })
    assert.ok(popup.textContent?.includes('Return the browser to the app'))
    assert.equal(popup.getAttribute('data-side'), 'bottom', 'under the ✕, not over the page')
  })

  it('on Linux keeps the system\'s frame as the one header: the page shows only the tools, no second «✕»', () => {
    const ua = navigator.userAgent
    const g = globalThis as { isTauri?: boolean }
    Object.defineProperty(navigator, 'userAgent', { value: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15', configurable: true })
    g.isTauri = true
    try {
      renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
      assert.ok(!document.querySelector('[data-browser-window-titlebar]'), 'no page title bar under the system\'s')
      assert.ok(document.querySelector('[data-browser-window-tools]'))
      assert.equal(document.querySelectorAll('[data-header-control]').length, 0, 'no «–»/«✕» twice')
      assert.ok(screen.getByRole('button', { name: 'Switch browser window' }))
    } finally {
      delete g.isTauri
      Object.defineProperty(navigator, 'userAgent', { value: ua, configurable: true })
    }
  })

  it('never asks before «✕» in the standalone window, even when the tabs would not come back on a stop', async () => {
    let docks = 0
    api.browserDock = async () => { docks += 1 }
    api.browserState = async () => ({ id: 'client-a', name: 'Client A', run: 3, failed: null, restoreSession: false })

    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    await userClick(screen.getByRole('button', { name: 'Return the browser to the app' }))
    await waitFor(() => assert.equal(docks, 1))
    assert.ok(!screen.queryByRole('alertdialog'), 'nothing is lost: the browser keeps running in the app')
  })

  it('asks before the work area\'s «✕» stops a browser whose profile does not restore its session', async () => {
    const origListProfiles = api.listProfiles
    const origBrowserClose = api.browserClose
    const closed: string[] = []
    api.listProfiles = async () => [{
      id: 'ask-p', name: 'Ask P', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'ready',
    }]
    api.browserClose = async id => { closed.push(id) }
    api.browserState = async () => ({ id: 'ask-p', name: 'Ask P', run: 3, failed: null, restoreSession: false })
    try {
      refreshProfiles()
      await act(async () => { workspaces.openBrowser('ask-p') })
      renderUi(h(BrowserWorkspace, { profile: 'ask-p', browser: { requestSeq: 0 } }))
      await waitFor(() => assert.ok(screen.getByText('Machine is stopped')))
      // The hint holds whatever the setting: no promise the dialog takes back.
      const close = screen.getByRole('button', { name: 'Close browser' })
      await act(async () => { fireEvent.pointerEnter(close, { pointerType: 'mouse' }); fireEvent.mouseEnter(close); fireEvent.mouseMove(close) })
      await waitFor(() => assert.equal(document.querySelector('[data-slot="tooltip-popup"][data-open] [data-slot="tooltip-hint"]')?.textContent, 'Quit this browser'), { timeout: 2000 })
      await act(async () => { fireEvent.pointerLeave(close, { pointerType: 'mouse' }); fireEvent.mouseLeave(close) })
      await userClick(close)
      const ask = await screen.findByRole('alertdialog')
      assert.ok(within(ask).getByText('“Restore the last session” is off for this profile: its open tabs will not come back.'))
      await userClick(within(ask).getByRole('button', { name: 'Close browser' }))
      await waitFor(() => assert.deepEqual(closed, ['ask-p']), 'the work area\'s «✕» stops the browser')
    } finally {
      api.listProfiles = origListProfiles
      api.browserClose = origBrowserClose
      dropProfile('ask-p')
      refreshProfiles()
    }
  })

  it('routes clipboard.write through api.clipboardWrite', async () => {
    const written: string[] = []
    api.clipboardWrite = async text => { written.push(text) }
    await clipboard.write('hello native clipboard')
    assert.deepEqual(written, ['hello native clipboard'])
  })

  it('keeps field text intact when Cut clipboard write rejects', async () => {
    const input = document.body.appendChild(document.createElement('input'))
    input.value = 'keep-me'
    input.setSelectionRange(0, 7)
    try {
      const items = fieldItems(input, {
        write: () => Promise.reject(new Error('clipboard unavailable')),
        read: async () => null,
      })
      const cut = items.find(i => typeof i === 'object' && 'run' in i && i.label === 'Cut')
      assert.ok(cut && 'run' in cut)
      cut.run()
      await new Promise(r => setTimeout(r, 10))
      assert.equal(input.value, 'keep-me', 'Cut must not delete text when clipboard write fails')
    } finally {
      input.remove()
    }
  })

  it('closes at once and hides the orphan divider when the machine is stopped in BrowserWorkspace', async () => {
    const origListProfiles = api.listProfiles
    const origBrowserClose = api.browserClose
    const closed: string[] = []
    api.listProfiles = async () => [{
      id: 'stopped-p', name: 'Stopped P', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'ready',
    }]
    api.browserClose = async id => { closed.push(id) }
    try {
      refreshProfiles()
      await act(async () => { workspaces.openBrowser('stopped-p') })
      renderUi(h(BrowserWorkspace, { profile: 'stopped-p', browser: { requestSeq: 0 } }))
      await waitFor(() => assert.ok(screen.getByText('Machine is stopped')))
      const bar = document.querySelector('[data-browser-workspace-bar]')!
      assert.ok(!bar.querySelector('.border-s'), 'no orphan vertical divider when toolbar is empty')
      await userClick(screen.getByRole('button', { name: 'Close browser' }))
      await waitFor(() => assert.deepEqual(closed, ['stopped-p']))
      assert.ok(!screen.queryByRole('alertdialog'))
      assert.equal(workspaceNow('stopped-p').surface, 'hub')
    } finally {
      api.listProfiles = origListProfiles
      api.browserClose = origBrowserClose
      dropProfile('stopped-p')
      refreshProfiles()
    }
  })
})
