/* Settings → Browser extension: Cancel aborts a stalled browser launch cleanly
   (ignoring late resolutions) and the client-side safety timeout transitions
   into manual copy-link instructions instead of spinning forever. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import type { BrowserHostStatus, NativeHostStatus, OpenedBrowser } from '../src/shared/browser-types.ts'
import {
  BrowserExtensionSection,
  type BrowserExtensionOps,
} from '../src/features/settings/components/BrowserExtensionSection.tsx'

function firefoxRow(): BrowserHostStatus {
  return {
    id: 'firefox',
    label: 'Firefox',
    kind: 'firefox',
    installed: false,
    validWrapper: false,
    allowedId: null,
    present: true,
    seen: null,
    extensionsPage: 'about:debugging#/runtime/this-firefox',
  }
}

function makeStatus(): NativeHostStatus {
  return {
    cliReady: true,
    wrapperInstalled: false,
    extensionAvailable: true,
    extensionDisplayPath: '~/Library/Application Support/Anclav/browser-extension',
    extensionPath: '/tmp/anclav-ext',
    firefoxManifestPath: '/tmp/anclav-ext/firefox/manifest.json',
    extensionVersion: null,
    defaultExtensionId: 'cldmgddemipohbgefdbgjdemdgcoedcc',
    defaultFirefoxId: '{3f2a9c1e-7b4d-4e8a-9c21-5d6e7f8a9b0c}',
    allowedIds: [],
    browsers: [firefoxRow()],
  }
}

function makeOps(over: Partial<BrowserExtensionOps> = {}): BrowserExtensionOps {
  const status = makeStatus()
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

describe('BrowserExtensionSection cancel and safety timeout', () => {
  it('clears busy and guide immediately on Cancel and ignores a late-resolving launch', async () => {
    let resolveLate: (value: OpenedBrowser) => void = () => {}
    const copied: string[] = []
    renderUi(h(BrowserExtensionSection, {
      ops: makeOps({
        openBrowserExtensions: () => new Promise<OpenedBrowser>(resolve => { resolveLate = resolve }),
        clipboardWrite: text => { copied.push(text); return Promise.resolve() },
      }),
    }))

    const addBtn = await screen.findByRole('button', { name: 'Add to Firefox' }) as HTMLButtonElement
    await userClick(addBtn)
    assert.ok(await screen.findByText('Opening Firefox…'))
    assert.equal(addBtn.disabled, true)

    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(screen.queryByText('Opening Firefox…'), null)
    assert.equal(addBtn.disabled, false, 'Add button is usable again immediately after Cancel')

    await act(async () => { resolveLate('page') })
    assert.equal(screen.queryByText(/Firefox is open/), null, 'late resolution from aborted launch is ignored')
    assert.deepEqual(copied, [])
  })

  it('falls back to manual copy-link instructions when the launch stalls past the safety timeout', async () => {
    const copied: string[] = []
    renderUi(h(BrowserExtensionSection, {
      openTimeoutMs: 40,
      ops: makeOps({
        openBrowserExtensions: () => new Promise<OpenedBrowser>(() => {}),
        clipboardWrite: text => { copied.push(text); return Promise.resolve() },
      }),
    }))

    await userClick(await screen.findByRole('button', { name: 'Add to Firefox' }))
    assert.ok(await screen.findByText('Opening Firefox…'))
    await waitFor(
      () => assert.ok(screen.getByText('Open Firefox: the address of its extensions page is copied.')),
      { timeout: 2000 },
    )
    assert.deepEqual(copied, ['about:debugging#/runtime/this-firefox'])
  })
})
