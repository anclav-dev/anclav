/* Tests for browser-close-pref (read/write/fallback/cross-window storage sync),
   BrowserCloseDialog (remember + close/hide/cancel + reset), BrowserWindow
   Hide/Close buttons, and GeneralSettings Browser close button control. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { pickOption } from './new-profile-fixtures.ts'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { dropProfile, workspaceNow, workspaces } from '../src/app/workspace-mode-store.ts'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'
import { GeneralSettings } from '../src/features/settings/components/AppSections.tsx'
import { api, type CoreApi } from '../src/shared/api.ts'
import {
  readBrowserCloseBehavior, useBrowserCloseBehavior, writeBrowserCloseBehavior, type BrowserCloseBehavior,
} from '../src/shared/browser-close-pref.ts'
import { fieldItems } from '../src/shared/lib/context-menu.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { removeStored, STORAGE_KEYS, writeStored, type StorageLike } from '../src/shared/storage.ts'
import { BrowserCloseDialog } from '../src/shared/ui/browser-close-dialog.tsx'
import { clipboard } from '../src/shared/ui/context-menu.tsx'

function memoryStorage(): StorageLike {
  const map = new Map<string, string>()
  return {
    getItem: k => map.get(k) ?? null,
    setItem: (k, v) => { map.set(k, v) },
    removeItem: k => { map.delete(k) },
  }
}

function PrefViewer() {
  const [behavior] = useBrowserCloseBehavior()
  return h('output', { 'data-testid': 'pref' }, behavior)
}

describe('browser-close-pref', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.browserCloseBehavior)
  })

  it('defaults to ask, persists valid values, and falls back to ask on invalid data', () => {
    const store = memoryStorage()
    assert.equal(readBrowserCloseBehavior(store), 'ask')

    writeBrowserCloseBehavior('close', store)
    assert.equal(readBrowserCloseBehavior(store), 'close')

    writeBrowserCloseBehavior('hide', store)
    assert.equal(readBrowserCloseBehavior(store), 'hide')

    writeStored(STORAGE_KEYS.browserCloseBehavior, 'bogus', store)
    assert.equal(readBrowserCloseBehavior(store), 'ask')
  })

  it('syncs in-tab writes and cross-window storage events via useBrowserCloseBehavior', async () => {
    renderUi(h(PrefViewer))
    assert.equal(screen.getByTestId('pref').textContent, 'ask')

    await act(async () => { writeBrowserCloseBehavior('close') })
    assert.equal(screen.getByTestId('pref').textContent, 'close')

    writeStored(STORAGE_KEYS.browserCloseBehavior, 'hide')
    await act(async () => {
      window.dispatchEvent(new StorageEvent('storage', {
        key: STORAGE_KEYS.browserCloseBehavior.name,
        newValue: 'hide',
      }))
    })
    assert.equal(screen.getByTestId('pref').textContent, 'hide')
  })
})

describe('BrowserCloseDialog', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.browserCloseBehavior)
  })

  it('saves close when Remember my choice is checked and resets checkbox on reopen', async () => {
    let closed = 0
    let hidden = 0
    let open = true
    const onOpenChange = (next: boolean) => { open = next }

    const view = renderUi(h(BrowserCloseDialog, {
      open,
      onOpenChange,
      onConfirmClose: () => { closed += 1 },
      onHideInstead: () => { hidden += 1 },
    }))

    assert.ok(screen.getByText('Close browser?'))
    const checkbox = screen.getByRole('checkbox')
    assert.equal(checkbox.getAttribute('aria-checked'), 'false')
    await userClick(screen.getByText('Remember my choice'))
    assert.equal(checkbox.getAttribute('aria-checked'), 'true')

    await userClick(screen.getByRole('button', { name: 'Close browser' }))
    assert.equal(closed, 1)
    assert.equal(hidden, 0)
    assert.equal(open, false)
    assert.equal(readBrowserCloseBehavior(), 'close')

    // Reopening resets Remember my choice to unchecked.
    removeStored(STORAGE_KEYS.browserCloseBehavior)
    view.rerender(h(BrowserCloseDialog, {
      open: false, onOpenChange, onConfirmClose: () => { closed += 1 }, onHideInstead: () => { hidden += 1 },
    }))
    view.rerender(h(BrowserCloseDialog, {
      open: true, onOpenChange, onConfirmClose: () => { closed += 1 }, onHideInstead: () => { hidden += 1 },
    }))
    assert.equal(screen.getByRole('checkbox').getAttribute('aria-checked'), 'false')
  })

  it('saves hide when Hide instead is clicked with Remember checked', async () => {
    let closed = 0
    let hidden = 0
    renderUi(h(BrowserCloseDialog, {
      open: true,
      onOpenChange: () => {},
      onConfirmClose: () => { closed += 1 },
      onHideInstead: () => { hidden += 1 },
    }))

    await userClick(screen.getByText('Remember my choice'))
    await userClick(screen.getByRole('button', { name: 'Hide instead' }))
    assert.equal(hidden, 1)
    assert.equal(closed, 0)
    assert.equal(readBrowserCloseBehavior(), 'hide')
  })

  it('leaves preference at ask when Cancel is clicked', async () => {
    let closed = 0
    let hidden = 0
    let open = true
    renderUi(h(BrowserCloseDialog, {
      open,
      onOpenChange: next => { open = next },
      onConfirmClose: () => { closed += 1 },
      onHideInstead: () => { hidden += 1 },
    }))

    await userClick(screen.getByText('Remember my choice'))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(closed, 0)
    assert.equal(hidden, 0)
    assert.equal(open, false)
    assert.equal(readBrowserCloseBehavior(), 'ask')
  })
})

describe('BrowserWindow hide/close buttons and GeneralSettings control', () => {
  let saved: Pick<CoreApi, 'browserHide' | 'browserCloseWindow' | 'browserOpen' | 'browserState' | 'onBrowserState' | 'onBrowserPage' | 'clipboardWrite'>

  beforeEach(() => {
    saved = {
      browserHide: api.browserHide,
      browserCloseWindow: api.browserCloseWindow,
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
    removeStored(STORAGE_KEYS.browserCloseBehavior)
  })

  it('wires Hide and Close buttons in standalone BrowserWindow according to preference', async () => {
    let hides = 0
    let closes = 0
    api.browserHide = async () => { hides += 1 }
    api.browserCloseWindow = async () => { closes += 1 }

    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    await userClick(screen.getByRole('button', { name: 'Hide browser (keeps running)' }))
    assert.equal(hides, 1)

    // Default 'ask' opens dialog; clicking Close browser confirms.
    await userClick(screen.getByRole('button', { name: 'Close browser' }))
    assert.ok(await screen.findByText('Close browser?'))
    await userClick(screen.getAllByRole('button', { name: 'Close browser' }).at(-1)!)
    await waitFor(() => assert.equal(closes, 1))

    // Stored 'hide' hides immediately without opening dialog.
    writeBrowserCloseBehavior('hide')
    await userClick(screen.getByRole('button', { name: 'Close browser' }))
    assert.equal(hides, 2)
    assert.equal(screen.queryByText('Close browser?'), null)

    // Stored 'close' closes immediately without opening dialog.
    writeBrowserCloseBehavior('close')
    await userClick(screen.getByRole('button', { name: 'Close browser' }))
    assert.equal(closes, 2)
    assert.equal(screen.queryByText('Close browser?'), null)
  })

  it('exposes Browser close button selector in GeneralSettings', async () => {
    renderUi(h(GeneralSettings, { value: null, onChange: () => {} }))
    assert.ok(screen.getByRole('combobox', { name: 'Browser close button' }))
    await pickOption('Browser close button', 'Hide (keep running)')
    assert.equal(readBrowserCloseBehavior() as BrowserCloseBehavior, 'hide')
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

  it('bypasses BrowserCloseDialog and hides orphan divider when machine is stopped in BrowserWorkspace', async () => {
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
      assert.equal(bar.querySelector('.border-l'), null, 'no orphan vertical divider when toolbar is empty')
      await userClick(screen.getByRole('button', { name: 'Close browser' }))
      assert.equal(screen.queryByText('Close browser?'), null)
      assert.deepEqual(closed, ['stopped-p'])
      assert.equal(workspaceNow('stopped-p').surface, 'hub')
    } finally {
      api.listProfiles = origListProfiles
      api.browserClose = origBrowserClose
      dropProfile('stopped-p')
      refreshProfiles()
    }
  })
})
