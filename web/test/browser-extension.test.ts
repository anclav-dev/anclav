/* Settings → Browser extension: Chrome ID validation, status helpers,
   settings nav placement/search, NativeHostValue CoreError wording, and
   interactive single-section BrowserExtensionSection component flows. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import type { NativeHostStatus } from '../src/shared/browser-types.ts'
import { CoreError } from '../src/shared/core-errors.ts'
import {
  SETTINGS_GROUPS, hashOfSection, searchSections, sectionFromHash,
} from '../src/features/settings/model.ts'
import {
  browserDotTone,
  initialChromeExtensionId,
  isValidChromeExtensionId,
  normalizeChromeExtensionId,
  shortBrowserLabel,
} from '../src/features/settings/components/browser-extension.ts'
import {
  BrowserExtensionSection,
  type BrowserExtensionOps,
} from '../src/features/settings/components/BrowserExtensionSection.tsx'

const VALID_CHROME_ID = 'abcdefghijklmnopabcdefghijklmnop'
const OTHER_CHROME_ID = 'ponmlkjihgfedcbaponmlkjihgfedcba'

function makeStatus(overrides: Partial<NativeHostStatus> = {}): NativeHostStatus {
  return {
    cliReady: true,
    wrapperInstalled: false,
    extensionAvailable: true,
    extensionDisplayPath: '~/code/anclav/extensions/session-transfer',
    defaultFirefoxId: 'transfer@anclav.dev',
    browsers: [
      { id: 'chrome', label: 'Google Chrome', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
      { id: 'brave', label: 'Brave', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
      { id: 'chromium', label: 'Chromium', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
      { id: 'firefox', label: 'Firefox', kind: 'firefox', installed: false, validWrapper: false, allowedId: null },
    ],
    ...overrides,
  }
}

describe('browser extension helpers and navigation', () => {
  it('validates and normalizes Chromium extension IDs strictly', () => {
    assert.equal(isValidChromeExtensionId(''), true)
    assert.equal(isValidChromeExtensionId('   '), true)
    assert.equal(isValidChromeExtensionId(VALID_CHROME_ID), true)
    assert.equal(isValidChromeExtensionId(`  ${VALID_CHROME_ID}  `), true)
    assert.equal(isValidChromeExtensionId('a'.repeat(31)), false)
    assert.equal(isValidChromeExtensionId('a'.repeat(33)), false)
    assert.equal(isValidChromeExtensionId(`${'a'.repeat(31)}q`), false)
    assert.equal(isValidChromeExtensionId(`${'a'.repeat(31)}A`), false)
    assert.equal(isValidChromeExtensionId(`${'a'.repeat(31)}0`), false)

    assert.equal(normalizeChromeExtensionId(''), null)
    assert.equal(normalizeChromeExtensionId('   '), null)
    assert.equal(normalizeChromeExtensionId(` ${VALID_CHROME_ID} `), VALID_CHROME_ID)
  })

  it('picks dot tone, short label, and prefill ID from installed browser status', () => {
    const chromeOff = { id: 'chrome', label: 'Google Chrome', kind: 'chrome' as const, installed: false, validWrapper: false, allowedId: null }
    const chromeWarn = { id: 'chrome', label: 'Google Chrome', kind: 'chrome' as const, installed: true, validWrapper: false, allowedId: VALID_CHROME_ID }
    const chromeOk = { id: 'chrome', label: 'Google Chrome', kind: 'chrome' as const, installed: true, validWrapper: true, allowedId: VALID_CHROME_ID }
    const braveOff = { id: 'brave', label: 'Brave', kind: 'chrome' as const, installed: false, validWrapper: false, allowedId: null }

    assert.equal(browserDotTone(chromeOff), 'off')
    assert.equal(browserDotTone(chromeWarn), 'attention')
    assert.equal(browserDotTone(chromeOk), 'ok')
    assert.equal(shortBrowserLabel(chromeOff), 'Chrome')
    assert.equal(shortBrowserLabel(braveOff), 'Brave')

    const prefilled = makeStatus({
      browsers: [
        chromeOff,
        { id: 'brave', label: 'Brave', kind: 'chrome', installed: true, validWrapper: true, allowedId: VALID_CHROME_ID },
        { id: 'chromium', label: 'Chromium', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
        { id: 'firefox', label: 'Firefox', kind: 'firefox', installed: true, validWrapper: true, allowedId: 'transfer@anclav.dev' },
      ],
    })
    assert.equal(initialChromeExtensionId(prefilled), VALID_CHROME_ID)
    assert.equal(initialChromeExtensionId(makeStatus()), '')
    assert.equal(
      initialChromeExtensionId(makeStatus({ defaultExtensionId: 'cldmgddemipohbgefdbgjdemdgcoedcc' })),
      'cldmgddemipohbgefdbgjdemdgcoedcc',
    )
  })

  it('places Browser extension inside Integrations & Labs under Environment and remaps #settings/extension', () => {
    const envGroup = SETTINGS_GROUPS.find(g => g.heading === 'Environment')
    assert.ok(envGroup)
    assert.ok(envGroup.items.some(i => i.id === 'integrations'))
    assert.equal(sectionFromHash('#settings/extension'), 'integrations')
    assert.equal(sectionFromHash('#settings/integrations'), 'integrations')
    assert.equal(hashOfSection('integrations'), '#settings/integrations')

    for (const q of ['extension', 'cookies', 'session', 'transfer', 'chrome', 'brave', 'firefox']) {
      assert.ok(searchSections(q).some(item => item.id === 'integrations'), `query "${q}" should match integrations`)
    }
  })

  it('formats nativeHostValue CoreErrors for chromeId and firefoxId', () => {
    const chromeErr = new CoreError({ kind: 'invalid', code: 'nativeHostValue', params: { why: 'chromeId' } })
    assert.equal(chromeErr.message, 'A Chrome extension ID must be 32 lowercase letters from a to p.')
    const ffErr = new CoreError({ kind: 'invalid', code: 'nativeHostValue', params: { why: 'firefoxId' } })
    assert.equal(ffErr.message, 'A Firefox add-on ID must be name@domain or a UUID in curly braces.')
  })
})

describe('BrowserExtensionSection', () => {
  it('renders a single unified section and handles reveal, validation, connect, reconnect, and disconnect', async () => {
    const installedCalls: Array<[string | null, string | null]> = []
    let uninstallCount = 0
    let revealCount = 0

    const initial = makeStatus({
      wrapperInstalled: true,
      browsers: [
        { id: 'chrome', label: 'Google Chrome', kind: 'chrome', installed: true, validWrapper: true, allowedId: VALID_CHROME_ID },
        { id: 'brave', label: 'Brave', kind: 'chrome', installed: true, validWrapper: false, allowedId: VALID_CHROME_ID },
        { id: 'chromium', label: 'Chromium', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
        { id: 'firefox', label: 'Firefox', kind: 'firefox', installed: true, validWrapper: true, allowedId: 'transfer@anclav.dev' },
      ],
    })
    const afterReconnect = makeStatus({
      wrapperInstalled: true,
      browsers: [
        { id: 'chrome', label: 'Google Chrome', kind: 'chrome', installed: true, validWrapper: true, allowedId: OTHER_CHROME_ID },
        { id: 'brave', label: 'Brave', kind: 'chrome', installed: true, validWrapper: true, allowedId: OTHER_CHROME_ID },
        { id: 'chromium', label: 'Chromium', kind: 'chrome', installed: true, validWrapper: true, allowedId: OTHER_CHROME_ID },
        { id: 'firefox', label: 'Firefox', kind: 'firefox', installed: true, validWrapper: true, allowedId: 'transfer@anclav.dev' },
      ],
    })
    const afterDisconnect = makeStatus()

    const ops: BrowserExtensionOps = {
      nativeHostStatus: () => Promise.resolve(initial),
      installNativeHost: (cid, fid) => {
        installedCalls.push([cid, fid])
        return Promise.resolve(afterReconnect)
      },
      uninstallNativeHost: () => {
        uninstallCount += 1
        return Promise.resolve(afterDisconnect)
      },
      revealExtensionFolder: () => {
        revealCount += 1
        return Promise.resolve()
      },
    }

    const { container } = renderUi(h(BrowserExtensionSection, { ops }))
    const sectionHeading = await screen.findByRole('heading', { level: 2, name: 'Browser extension' })
    assert.ok(sectionHeading)
    assert.equal(container.querySelectorAll('section').length, 1, 'must render one unified SettingsSection')
    assert.equal(container.querySelectorAll('ol').length, 0, 'must not render nested numbered sub-lists')

    const step1 = screen.getByRole('heading', { level: 3, name: 'Load the extension in your browser' })
    const step2 = screen.getByRole('heading', { level: 3, name: 'Connect the local helper' })
    const statusRow = screen.getByRole('heading', { level: 3, name: 'Connected browsers' })
    assert.ok(Boolean(step1.compareDocumentPosition(step2) & Node.DOCUMENT_POSITION_FOLLOWING))
    assert.ok(Boolean(step2.compareDocumentPosition(statusRow) & Node.DOCUMENT_POSITION_FOLLOWING))

    // Compact browser status strip shows all 4 browsers with state labels.
    assert.ok(screen.getByRole('listitem', { name: 'Chrome: Connected' }))
    assert.ok(screen.getByRole('listitem', { name: 'Brave: Needs update' }))
    assert.ok(screen.getByRole('listitem', { name: 'Chromium: Not installed' }))
    assert.ok(screen.getByRole('listitem', { name: 'Firefox: Connected' }))
    assert.ok(screen.getByText('Needs update'))
    assert.ok(screen.getByText('~/code/anclav/extensions/session-transfer'))
    assert.ok(screen.getByText('Click the anclav icon in your browser toolbar to transfer a session.'))
    assert.ok(screen.getByText('Connects locally via browser Native Messaging — no open ports.'))

    // Expand collapsible Custom extension ID to edit/validate ID manually.
    await userClick(screen.getByRole('button', { name: 'Custom extension ID' }))
    const input = await screen.findByLabelText('Chrome / Brave extension ID') as HTMLInputElement
    assert.equal(input.value, VALID_CHROME_ID)
    assert.equal(input.maxLength, 64)

    // Invalid ID shows inline validation hint and disables Reconnect button.
    await act(async () => { fireEvent.change(input, { target: { value: 'bad-id' } }) })
    assert.ok(screen.getByText('Enter 32 lowercase letters from a to p, or leave empty.'))
    const reconnectBtn = screen.getByRole('button', { name: 'Reconnect' }) as HTMLButtonElement
    assert.equal(reconnectBtn.disabled, true)

    // Valid ID with surrounding whitespace re-enables Reconnect and passes trimmed value.
    await act(async () => { fireEvent.change(input, { target: { value: `  ${OTHER_CHROME_ID}  ` } }) })
    assert.equal(reconnectBtn.disabled, false)
    await userClick(reconnectBtn)
    await waitFor(() => {
      assert.deepEqual(installedCalls, [[OTHER_CHROME_ID, null]])
      assert.equal(screen.queryByText('Needs update'), null)
      assert.ok(screen.getByRole('listitem', { name: 'Chromium: Connected' }))
    })

    // Step 1 Reveal folder invokes revealExtensionFolder.
    await userClick(screen.getByRole('button', { name: 'Reveal folder' }))
    await waitFor(() => assert.equal(revealCount, 1))

    // Disconnect removes manifests, hides Disconnect button and toolbar reminder, switches primary CTA to Connect.
    await userClick(screen.getByRole('button', { name: 'Disconnect' }))
    await waitFor(() => {
      assert.equal(uninstallCount, 1)
      assert.equal(screen.queryByRole('button', { name: 'Disconnect' }), null)
      assert.equal(screen.queryByText('Click the anclav icon in your browser toolbar to transfer a session.'), null)
      assert.ok(screen.getByRole('button', { name: 'Install helper' }))
      assert.ok(screen.getByRole('listitem', { name: 'Chrome: Not installed' }))
    })
  })

  it('hides Disconnect when disconnected, hides Reveal folder when unavailable, and shows inline install error', async () => {
    const ops: BrowserExtensionOps = {
      nativeHostStatus: () => Promise.resolve(makeStatus({ cliReady: true, extensionAvailable: false, extensionDisplayPath: null })),
      installNativeHost: () => Promise.reject(new CoreError({ kind: 'invalid', code: 'nativeHostValue', params: { why: 'chromeId' } })),
      uninstallNativeHost: () => Promise.resolve(makeStatus()),
      revealExtensionFolder: () => Promise.resolve(),
    }

    renderUi(h(BrowserExtensionSection, { ops }))
    const connectBtn = await screen.findByRole('button', { name: 'Install helper' })
    assert.equal(screen.queryByRole('button', { name: 'Reveal folder' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Disconnect' }), null)
    assert.ok(screen.getByText('Extension folder is not available in this build.'))
    assert.equal(screen.queryByText('Click the anclav icon in your browser toolbar to transfer a session.'), null)
    assert.ok(screen.getByText('Connects locally via browser Native Messaging — no open ports.'))

    await userClick(connectBtn)
    assert.ok(await screen.findByText('A Chrome extension ID must be 32 lowercase letters from a to p.'))
  })

  it('disables Connect and shows warning when CLI is missing', async () => {
    const ops: BrowserExtensionOps = {
      nativeHostStatus: () => Promise.resolve(makeStatus({ cliReady: false })),
      installNativeHost: () => Promise.resolve(makeStatus()),
      uninstallNativeHost: () => Promise.resolve(makeStatus()),
      revealExtensionFolder: () => Promise.resolve(),
    }

    renderUi(h(BrowserExtensionSection, { ops }))
    const connectBtn = await screen.findByRole('button', { name: 'Install helper' }) as HTMLButtonElement
    assert.equal(connectBtn.disabled, true)
    assert.ok(screen.getByText('The anclav CLI binary is missing. Reinstall the app before installing the helper.'))
  })
})
