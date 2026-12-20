/* Full 100% `BrowserWorkspace` + 1-click pop-out / dock handoffs,
   keyboard focus isolation, and responsive aspect-fit scaling. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'
import { useEffect } from 'react'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { useBrowserPages } from '../src/app/browser-pages.ts'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import {
  closeBrowser, dropProfile, useWorkspace, workspaceNow, workspaces,
} from '../src/app/workspace-mode-store.ts'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'
import { BrowserFailed } from '../src/features/browser/BrowserFailed.tsx'
import { KeyTranslator, XK } from '../src/features/browser/keys.ts'
import { clampViewport } from '../src/features/browser/view-crop.ts'
import { keysFor } from '../src/features/browser/view-keys.ts'
import { BrowserRuntimeNotice } from '../src/features/profile/BrowserRuntimeNotice.tsx'
import { api, CoreError, type CoreApi, type ProfileSummary } from '../src/shared/api.ts'
import { showInBrowserWindow, showInProfileBrowser } from '../src/shared/browser-pages.ts'
import { isMacPlatform, type Overrides } from '../src/shared/lib/keybindings.ts'
import { useKeybindings } from '../src/shared/lib/use-keybindings.ts'
import { profileSummary, refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored } from '../src/shared/storage.ts'

type Stubbed = Pick<
  CoreApi,
  'browserOpen' | 'browserClose' | 'browserEmbeddedHidden' | 'browserDock' | 'browserShow' | 'browserState'
  | 'onBrowserState' | 'onBrowserPage' | 'onBrowserPoppedOut' | 'onBrowserDock'
  | 'listProfiles' | 'imageDownload' | 'appSettings' | 'terminalType' | 'browserInstallVps'
>

function EmbeddedHost({ profile, onOpenProfile }: { profile: string; onOpenProfile: (id: string) => void }) {
  useBrowserPages(onOpenProfile)
  const ws = useWorkspace(profile)
  return ws.surface === 'browser' ? h(BrowserWorkspace, { profile, browser: ws.browser }) : null
}

describe('BrowserWorkspace and pop-out/dock handoffs', () => {
  let was: Stubbed
  let openedIds: Array<{ id?: string; url?: string }>
  let closedIds: string[]
  let hiddenIds: string[]
  let shownWindows: Array<{ id: string; url?: string }>
  let dockedCount: number
  let firePoppedOut: (payload: { id: string }) => void
  let fireDock: (payload: { id: string }) => void

  beforeEach(() => {
    was = {
      browserOpen: api.browserOpen,
      browserClose: api.browserClose,
      browserEmbeddedHidden: api.browserEmbeddedHidden,
      browserDock: api.browserDock,
      browserShow: api.browserShow,
      browserState: api.browserState,
      onBrowserState: api.onBrowserState,
      onBrowserPage: api.onBrowserPage,
      onBrowserPoppedOut: api.onBrowserPoppedOut,
      onBrowserDock: api.onBrowserDock,
      listProfiles: api.listProfiles,
      imageDownload: api.imageDownload,
      appSettings: api.appSettings,
      terminalType: api.terminalType,
      browserInstallVps: api.browserInstallVps,
    }
    openedIds = []
    closedIds = []
    hiddenIds = []
    shownWindows = []
    dockedCount = 0
    firePoppedOut = () => {}
    fireDock = () => {}
    api.browserOpen = async (id, url) => {
      openedIds.push({ id, url })
      return { screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] }
    }
    api.browserClose = async id => { closedIds.push(id) }
    api.browserEmbeddedHidden = async id => { hiddenIds.push(id) }
    api.browserDock = async () => { dockedCount += 1 }
    api.browserShow = async (id, url) => { shownWindows.push({ id, url }) }
    api.browserState = async id => ({ id: id ?? 'client-a', name: 'Client A', run: null, failed: null })
    api.onBrowserState = () => () => {}
    api.onBrowserPage = () => () => {}
    api.onBrowserPoppedOut = listener => { firePoppedOut = listener; return () => {} }
    api.onBrowserDock = listener => { fireDock = listener; return () => {} }
  })

  afterEach(() => {
    Object.assign(api, was)
    dropProfile('client-a')
  })

  it('opens BrowserWorkspace and pops out to a standalone window without closing the guest browser', async () => {
    const navigated: string[] = []
    renderUi(h(EmbeddedHost, { profile: 'client-a', onOpenProfile: id => navigated.push(id) }))

    await act(async () => { showInProfileBrowser('client-a', 'https://example.com') })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))
    await waitFor(() => assert.equal(openedIds.length, 1))
    assert.deepEqual(openedIds[0], { id: 'client-a', url: 'https://example.com' })
    assert.deepEqual(navigated, ['client-a'])

    await userClick(await screen.findByRole('button', { name: 'Open in a separate window' }))
    await waitFor(() => assert.equal(workspaceNow('client-a').surface, 'hub'))
    assert.deepEqual(shownWindows, [{ id: 'client-a', url: undefined }])
    assert.deepEqual(closedIds, [], 'pop-out must keep the guest browser alive')
  })

  it('keeps guest browser running when toggling back to hub and closes it only on explicit Close browser', async () => {
    renderUi(h(EmbeddedHost, { profile: 'client-a', onOpenProfile: () => {} }))
    await act(async () => { workspaces.openBrowser('client-a') })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))

    // Switching back to hub leaves the guest browser alive.
    await act(async () => { workspaces.showHub('client-a') })
    assert.equal(workspaceNow('client-a').surface, 'hub')
    assert.deepEqual(closedIds, [], 'returning to Control Hub keeps guest browser running')

    // Re-enter, click «–» (keeps running), then re-enter and «✕» closes at once: its tabs come back at its next start.
    await act(async () => { workspaces.openBrowser('client-a') })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Hide browser (keeps running)' })))
    await userClick(screen.getByRole('button', { name: 'Hide browser (keeps running)' }))
    assert.equal(workspaceNow('client-a').surface, 'hub')
    assert.deepEqual(closedIds, [], 'Hide browser keeps guest browser running')
    assert.ok(hiddenIds.includes('client-a'), 'Hide notifies backend via browserEmbeddedHidden')

    await act(async () => { workspaces.openBrowser('client-a') })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Close browser' })))
    await userClick(screen.getByRole('button', { name: 'Close browser' }))
    assert.equal(screen.queryByRole('dialog'), null, 'closing the browser asks nothing')
    await waitFor(() => assert.equal(workspaceNow('client-a').surface, 'hub'))
    assert.deepEqual(closedIds, ['client-a'])
  })

  it('handles browser:popped-out and browser:dock desktop handoff events seamlessly', async () => {
    const navigated: string[] = []
    renderUi(h(EmbeddedHost, { profile: 'client-a', onOpenProfile: id => navigated.push(id) }))

    await act(async () => { fireDock({ id: 'client-a' }) })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))
    assert.deepEqual(navigated, ['client-a'])

    await act(async () => { firePoppedOut({ id: 'client-a' }) })
    await waitFor(() => assert.equal(workspaceNow('client-a').surface, 'hub'))
    assert.deepEqual(closedIds, [], 'popped-out event detaches without killing the browser')

    await act(async () => { showInBrowserWindow('client-a', 'https://example.org') })
    assert.deepEqual(shownWindows, [{ id: 'client-a', url: 'https://example.org' }])
  })

  it('returns the standalone BrowserWindow\'s browser to the app with its «✕»', async () => {
    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    assert.equal(screen.queryByRole('button', { name: 'Dock in right panel' }), null, 'one control for it: «✕»')
    await userClick(screen.getByRole('button', { name: 'Return the browser to the app' }))
    assert.equal(dockedCount, 1)
  })

  it('delivers a new URL when reopening BrowserWorkspace after closing it', async () => {
    renderUi(h(EmbeddedHost, { profile: 'client-a', onOpenProfile: () => {} }))

    await act(async () => { showInProfileBrowser('client-a', 'https://example.com/first') })
    await waitFor(() => assert.equal(openedIds.length, 1))
    assert.deepEqual(openedIds[0], { id: 'client-a', url: 'https://example.com/first' })

    await act(async () => { closeBrowser('client-a') })
    assert.equal(workspaceNow('client-a').surface, 'hub')

    await act(async () => { showInProfileBrowser('client-a', 'https://example.com/second') })
    await waitFor(() => assert.equal(openedIds.length, 2))
    assert.deepEqual(openedIds[1], { id: 'client-a', url: 'https://example.com/second' })
  })

  it('never writes transient browser state or URLs to localStorage', async () => {
    renderUi(h(EmbeddedHost, { profile: 'client-a', onOpenProfile: () => {} }))

    await act(async () => { workspaces.newTerminal('client-a') })
    await act(async () => { showInProfileBrowser('client-a', 'https://oauth.example/callback?code=top-secret-42') })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))

    const raw = readStored(STORAGE_KEYS.workAreas) ?? ''
    assert.equal(raw.includes('top-secret-42'), false, 'OAuth URL must never be written to localStorage')
    assert.equal(raw.includes('browser'), false, 'transient browser state must never be persisted to localStorage')
    assert.equal(raw.includes('terminalTabs'), true, 'terminal tab slots stay persisted')
  })

  it('pre-flights browserCap in BrowserWorkspace instead of mounting BrowserPane when notInstalled, noLayer, needsRestart, or onServer', async () => {
    const baseSummary = (overrides: Partial<ProfileSummary>): ProfileSummary => ({
      id: 'pf-check',
      name: 'Preflight',
      state: 'running',
      exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0,
      browserCap: 'notInstalled',
      location: 'local',
      runtimeMode: 'micro_vm',
      encrypted: false,
      components: [],
      ...overrides,
    })

    // 1. notInstalled: does not mount BrowserPane / call api.browserOpen, offers 1-click Install browser.
    api.listProfiles = async () => [baseSummary({ browserCap: 'notInstalled' })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.browserCap, 'notInstalled'))
    const v1 = renderUi(h(BrowserWorkspace, { profile: 'pf-check', browser: { requestSeq: 0 } }))
    assert.ok(v1.container.querySelector('[data-browser-preflight="notInstalled"]'))
    assert.ok(screen.getByRole('button', { name: 'Install browser' }))
    assert.equal(v1.container.querySelector('[data-browser-surface]'), null)
    assert.equal(openedIds.length, 0)
    v1.unmount()

    // 2. noLayer on local VM: shows pre-flight with Install browser + Open Settings -> Machines, never calls browserOpen.
    api.listProfiles = async () => [baseSummary({ browserCap: 'noLayer' })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.browserCap, 'noLayer'))
    const v2 = renderUi(h(BrowserWorkspace, { profile: 'pf-check', browser: { requestSeq: 0 } }))
    assert.ok(v2.container.querySelector('[data-browser-preflight="noLayer"]'))
    assert.ok(screen.getByRole('button', { name: 'Install browser' }))
    assert.ok(screen.getByRole('button', { name: 'Open Settings → Machines' }))
    assert.equal(openedIds.length, 0)
    v2.unmount()

    // 3. noLayer on Direct VPS: shows clean 1-click Install browser (zero raw shell wall) and calls browserInstallVps.
    let downloads = 0
    const vpsInstalledIds: string[] = []
    const typedInTerminal: Array<{ id: string; text: string }> = []
    api.imageDownload = async () => { downloads += 1 }
    api.terminalType = async (id, text) => { typedInTerminal.push({ id, text }) }
    api.browserInstallVps = async id => {
      vpsInstalledIds.push(id)
      return { status: 'installed' }
    }
    api.listProfiles = async () => [baseSummary({ browserCap: 'noLayer', location: 'server', runtimeMode: 'direct_host' })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.runtimeMode, 'direct_host'))
    const v3 = renderUi(h(BrowserWorkspace, { profile: 'pf-check', browser: { requestSeq: 0 } }))
    assert.ok(v3.container.querySelector('[data-browser-preflight="noLayer-direct"]'))
    assert.equal(v3.container.querySelector('[data-slot="command-block"]'), null, 'no shell wall on screen')
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    assert.deepEqual(vpsInstalledIds, ['pf-check'])
    assert.deepEqual(typedInTerminal, [], 'no Terminal opened when background install succeeds')
    assert.ok(screen.getByRole('button', { name: 'Browser settings' }))
    assert.equal(screen.queryByRole('button', { name: 'Download VM runtime' }), null)
    assert.equal(downloads, 0)
    assert.equal(openedIds.length, 0)
    v3.unmount()

    // 4. needsRestart: shows Restart now action and invokes onRestart.
    let restarts = 0
    api.listProfiles = async () => [baseSummary({ browserCap: 'needsRestart', components: ['browser'] })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.browserCap, 'needsRestart'))
    const v4 = renderUi(h(BrowserWorkspace, {
      profile: 'pf-check',
      browser: { requestSeq: 0 },
      onRestart: () => { restarts += 1 },
    }))
    assert.ok(v4.container.querySelector('[data-browser-preflight="needsRestart"]'))
    await userClick(screen.getByRole('button', { name: 'Restart now' }))
    assert.equal(restarts, 1)
    assert.equal(openedIds.length, 0)
    v4.unmount()

    // 5. onServer: shows unavailable message without calling browserOpen.
    api.listProfiles = async () => [baseSummary({ browserCap: 'onServer', location: 'server' })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.browserCap, 'onServer'))
    const v5 = renderUi(h(BrowserWorkspace, { profile: 'pf-check', browser: { requestSeq: 0 } }))
    assert.ok(v5.container.querySelector('[data-browser-preflight="onServer"]'))
    assert.ok(screen.getByText('Browser is not available on a server'))
    assert.equal(openedIds.length, 0)
    v5.unmount()

    // 6. BrowserRuntimeNotice on Direct VPS falls back to Terminal only when backend returns needsSudo.
    let settingsChecks = 0
    typedInTerminal.length = 0
    api.listProfiles = async () => [baseSummary({ browserCap: 'noLayer', location: 'server', runtimeMode: 'direct_host' })]
    refreshProfiles()
    await waitFor(() => assert.equal(profileSummary('pf-check')?.browserCap, 'noLayer'))
    api.appSettings = async () => { settingsChecks += 1; return was.appSettings() }
    api.browserInstallVps = async () => ({ status: 'needsSudo', command: 'sudo apt-get install -y camoufox' })
    const v6 = renderUi(h(BrowserRuntimeNotice, { profileId: 'pf-check', isDirectHost: true, onChange: () => {} }))
    assert.ok(screen.getByText('Browser setup required on this VPS'))
    assert.equal(v6.container.querySelector('[data-slot="command-block"]'), null, 'no shell wall in notice')
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.deepEqual(typedInTerminal, [{ id: 'pf-check', text: 'sudo apt-get install -y camoufox\r' }]))
    assert.equal(settingsChecks, 0)
    assert.equal(downloads, 0)
    v6.unmount()

    // 7. BrowserFailed renders Direct VPS "Run in Terminal:" command inline via CommandBlock.
    const err = new CoreError({
      kind: 'failed',
      code: 'browserFailed',
      params: { detail: 'Camoufox is not installed on this VPS. Run in Terminal:\napt-get install -y xvnc' },
    })
    const v7 = renderUi(h(BrowserFailed, { error: err, retry: () => {} }))
    assert.ok(screen.getByText('Camoufox is not installed on this VPS.'))
    const cmdBlock = v7.container.querySelector('[data-slot="command-block"]')
    assert.ok(cmdBlock?.textContent?.includes('apt-get install -y xvnc'))
    assert.equal(screen.queryByRole('button', { name: 'Copy details' }), null)
    v7.unmount()
  })
})

function AppKeysHarness({
  profile, events, onSaveReady,
}: {
  profile: string
  events: string[]
  onSaveReady?: (save: (next: Overrides) => void) => void
}) {
  const { save } = useKeybindings()
  useEffect(() => { onSaveReady?.(save) }, [onSaveReady, save])
  useAppKeys({
    profile,
    onToggleSidebar: () => events.push('sidebar.toggle'),
    onSettings: () => events.push('settings.open'),
    onProfile: id => events.push(`profile:${id}`),
    onNewProfile: () => events.push('profile.new'),
    onSwitcher: () => events.push('switcher.open'),
  })
  return null
}

describe('embedded browser focus isolation and aspect-fit scaling', () => {
  it('intercepts active app navigation chords before noVNC canvas while forwarding ⌘⇧K and unbound chords to Firefox', async () => {
    const wasSetKeybindings = api.setKeybindings
    api.setKeybindings = async () => {}
    dropProfile('client-a')
    await act(async () => {
      workspaces.newTerminal('client-a')
      workspaces.openBrowser('client-a')
    })
    const appEvents: string[] = []
    const keyCtl: { save?: (next: Overrides) => void } = {}
    renderUi(h(AppKeysHarness, { profile: 'client-a', events: appEvents, onSaveReady: fn => { keyCtl.save = fn } }))

    const vncSent: Array<{ keysym: number; down: boolean }> = []
    const canvasReceived: string[] = []
    class FakeView extends EventTarget {
      sendKey(keysym: number, _code: string, down: boolean) { vncSent.push({ keysym, down }) }
    }
    const surface = document.body.appendChild(document.createElement('div'))
    surface.setAttribute('data-browser-surface', '')
    const screenEl = surface.appendChild(document.createElement('div'))
    const canvas = screenEl.appendChild(document.createElement('canvas'))
    canvas.addEventListener('keydown', e => {
      e.preventDefault()
      e.stopPropagation()
      canvasReceived.push(e.code)
      vncSent.push({ keysym: 0xdead, down: true })
    })
    const stop = keysFor(new FakeView() as unknown as Parameters<typeof keysFor>[0], screenEl, { embedded: true })
    const mac = isMacPlatform()
    const mod = mac ? { metaKey: true, ctrlKey: false } : { metaKey: false, ctrlKey: true }
    try {
      for (const [code, key] of [['KeyK', 'k'], ['KeyB', 'b'], ['Backslash', '\\'], ['Comma', ',']]) {
        await act(async () => {
          canvas.dispatchEvent(new KeyboardEvent('keydown', { key, code, ...mod, bubbles: true, cancelable: true }))
        })
      }
      assert.deepEqual(appEvents, ['switcher.open', 'sidebar.toggle', 'settings.open'])
      assert.equal(workspaceNow('client-a').terminal.splitSlot, 2, '⌘\\ split the bottom terminal')
      assert.deepEqual(canvasReceived, [], 'noVNC canvas never receives app navigation chords')
      assert.deepEqual(vncSent, [], 'no keys leaked to guest VNC')

      canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Meta', code: 'MetaLeft', metaKey: true, bubbles: true }))
      assert.deepEqual(vncSent, [{ keysym: XK.ControlL, down: true }])
      canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'h', code: 'KeyH', metaKey: true, bubbles: true, cancelable: true }))
      assert.deepEqual(canvasReceived, [], 'noVNC canvas never receives pass-through window chord')
      assert.deepEqual(vncSent.at(-1), { keysym: XK.ControlL, down: false }, 'held Ctrl released on pass-through')

      // ⌘⇧K / Ctrl+Shift+K (Firefox Web Console) is not bound in useAppKeys and must reach Firefox.
      vncSent.length = 0
      await act(async () => {
        canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'K', code: 'KeyK', ...mod, shiftKey: true, bubbles: true, cancelable: true }))
      })
      assert.equal(appEvents.length, 3, 'shifted K does not trigger switcher.open')
      assert.equal(vncSent.some(ev => ev.keysym === 0x6b && ev.down), true, '⌘⇧K / Ctrl+Shift+K reaches Firefox')

      // Unbinding switcher.open lets ⌘K / Ctrl+K reach Firefox too.
      assert.ok(keyCtl.save, 'useKeybindings save callback ready')
      await act(async () => { keyCtl.save?.({ 'switcher.open': '' }) })
      vncSent.length = 0
      await act(async () => {
        canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ...mod, bubbles: true, cancelable: true }))
      })
      assert.equal(appEvents.length, 3, 'unbound mod+k does not trigger switcher.open')
      assert.equal(vncSent.some(ev => ev.keysym === 0x6b && ev.down), true, 'unbound mod+k reaches Firefox')
    } finally {
      await act(async () => { keyCtl.save?.({}) })
      api.setKeybindings = wasSetKeybindings
      stop()
      surface.remove()
      dropProfile('client-a')
    }
  })

  it('lets Linux Ctrl+W reach the embedded browser surface instead of closing a terminal tab', async () => {
    const origPlatform = Object.getOwnPropertyDescriptor(navigator, 'platform')
    Object.defineProperty(navigator, 'platform', { value: 'Linux x86_64', configurable: true })
    dropProfile('client-a')
    await act(async () => {
      workspaces.newTerminal('client-a')
      workspaces.openBrowser('client-a')
    })
    const appEvents: string[] = []
    renderUi(h(AppKeysHarness, { profile: 'client-a', events: appEvents }))

    const surface = document.body.appendChild(document.createElement('div'))
    surface.setAttribute('data-browser-surface', '')
    const canvas = surface.appendChild(document.createElement('canvas'))
    let canvasSawCtrlW = false
    canvas.addEventListener('keydown', e => {
      if (e.ctrlKey && e.code === 'KeyW') canvasSawCtrlW = true
    })
    try {
      const beforeTabs = [...workspaceNow('client-a').terminal.tabs]
      await act(async () => {
        canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'w', code: 'KeyW', ctrlKey: true, bubbles: true, cancelable: true }))
      })
      assert.equal(canvasSawCtrlW, true, 'Ctrl+W inside embedded browser must reach the browser surface')
      assert.deepEqual(workspaceNow('client-a').terminal.tabs, beforeTabs, 'terminal tabs must remain intact')
    } finally {
      surface.remove()
      dropProfile('client-a')
      if (origPlatform) Object.defineProperty(navigator, 'platform', origPlatform)
      else Reflect.deleteProperty(navigator, 'platform')
    }
  })

  it('on Linux leaves Ctrl+W to the shell in a terminal and closes the tab on Ctrl+Shift+W', async () => {
    const origPlatform = Object.getOwnPropertyDescriptor(navigator, 'platform')
    Object.defineProperty(navigator, 'platform', { value: 'Linux x86_64', configurable: true })
    dropProfile('client-a')
    await act(async () => { workspaces.newTerminal('client-a') })
    const appEvents: string[] = []
    renderUi(h(AppKeysHarness, { profile: 'client-a', events: appEvents }))
    const drawer = document.body.appendChild(document.createElement('div'))
    drawer.setAttribute('data-terminal-drawer', '')
    // As xterm's input: it hears the keys in the target phase.
    const input = drawer.appendChild(document.createElement('textarea'))
    const shellSaw: string[] = []
    input.addEventListener('keydown', e => { shellSaw.push(`${e.shiftKey ? 'shift+' : ''}${e.code}`) })
    input.focus()
    const press = (shiftKey: boolean) => {
      const e = new KeyboardEvent('keydown', { key: 'w', code: 'KeyW', ctrlKey: true, shiftKey, bubbles: true, cancelable: true })
      input.dispatchEvent(e)
      return e
    }
    try {
      const tabs = [...workspaceNow('client-a').terminal.tabs]
      assert.equal(tabs.length, 1)
      let e = press(false)
      assert.equal(e.defaultPrevented, false, 'Ctrl+W is the shell\'s «delete the word before»')
      assert.deepEqual(shellSaw, ['KeyW'], 'Ctrl+W reaches the terminal')
      assert.deepEqual(workspaceNow('client-a').terminal.tabs, tabs, 'the tab stays open')
      await act(async () => { e = press(true) })
      assert.equal(e.defaultPrevented, true)
      assert.deepEqual(shellSaw, ['KeyW'], 'Ctrl+Shift+W is the app\'s, not the shell\'s')
      assert.deepEqual(workspaceNow('client-a').terminal.tabs, [], 'Ctrl+Shift+W closes the focused tab')
    } finally {
      drawer.remove()
      dropProfile('client-a')
      if (origPlatform) Object.defineProperty(navigator, 'platform', origPlatform)
      else Reflect.deleteProperty(navigator, 'platform')
    }
  })

  it('keeps ⌘W and unintercepted chords in the embedded browser while standalone ⌘W stays a window shortcut', () => {
    const embedded = new KeyTranslator(true, false)
    const standalone = new KeyTranslator(false, false)
    const key = (code: string, k: string, extra: Partial<Parameters<KeyTranslator['down']>[0]> = {}) =>
      ({ key: k, code, meta: true, alt: false, ctrl: false, shift: false, ...extra })
    for (const [code, k] of [['KeyK', 'k'], ['KeyB', 'b'], ['Backslash', '\\'], ['Comma', ',']]) {
      assert.equal(embedded.down(key(code, k)).pass, false, `embedded forwards unintercepted ⌘${k} to Firefox`)
    }
    assert.equal(embedded.down(key('KeyK', 'K', { shift: true })).pass, false, '⌘⇧K reaches Firefox Web Console')
    assert.equal(embedded.down(key('KeyK', 'k', { alt: true })).pass, false, '⌘⌥K reaches Firefox')
    assert.equal(embedded.down(key('KeyB', 'b', { alt: true })).pass, false, '⌘⌥B reaches Firefox')
    assert.equal(embedded.down(key('KeyW', 'w')).pass, false, '⌘W closes guest browser tab when embedded')
    assert.equal(standalone.down(key('KeyW', 'w')).pass, true, '⌘W stays a window shortcut when standalone')
    assert.equal(embedded.down(key('KeyC', 'c')).copy, true, '⌘C still copies in embedded browser')
    assert.equal(embedded.down(key('KeyV', 'v')).paste, true, '⌘V still pastes in embedded browser')
    assert.equal(embedded.down(key('KeyT', 't')).pass, false, '⌘T stays in embedded browser when focused')
  })

  it('releases held keys on focusout and ignores keystrokes outside the browser screen', () => {
    const sent: Array<{ keysym: number; down: boolean }> = []
    class FakeView extends EventTarget {
      sendKey(keysym: number, _code: string, down: boolean) { sent.push({ keysym, down }) }
    }
    const screenEl = document.body.appendChild(document.createElement('div'))
    const canvas = screenEl.appendChild(document.createElement('canvas'))
    const outside = document.body.appendChild(document.createElement('input'))
    const stop = keysFor(new FakeView() as unknown as Parameters<typeof keysFor>[0], screenEl, { embedded: true })
    try {
      canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Meta', code: 'MetaLeft', metaKey: true, bubbles: true }))
      assert.deepEqual(sent, [{ keysym: XK.ControlL, down: true }])

      screenEl.dispatchEvent(new FocusEvent('focusout', { relatedTarget: outside, bubbles: true }))
      assert.deepEqual(sent.at(-1), { keysym: XK.ControlL, down: false })

      const count = sent.length
      outside.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', code: 'KeyA', bubbles: true }))
      assert.equal(sent.length, count)
    } finally {
      stop()
      screenEl.remove()
      outside.remove()
    }
  })

  it('fills narrow and wide panes edge-to-edge while keeping chrome above minimum width and <= avail', () => {
    assert.deepEqual(clampViewport([1120, 800], [1920, 1080]), { width: 1120, height: 800 })
    assert.deepEqual(clampViewport([800, 700], [1920, 1080]), { width: 1024, height: 896 })
    assert.deepEqual(clampViewport([1600, 680], [1366, 768]), { width: 1366, height: 581 })
    assert.equal(clampViewport([0, 500], [1920, 1080]), null)
  })
})
