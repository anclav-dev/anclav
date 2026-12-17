/* Settings → Browser extension: each browser's state (not added, works,
   updating by itself, needs repair, added from an older place), only the
   browsers installed here, the «Add» flow (helper, page, clipboard, steps,
   noticing the extension by itself), Chrome ID validation under «More»,
   settings nav placement/search and NativeHostValue wording. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import type { BrowserHostStatus, NativeHostStatus } from '../src/shared/browser-types.ts'
import { CoreError } from '../src/shared/core-errors.ts'
import {
  SETTINGS_GROUPS, hashOfSection, searchSections, sectionFromHash,
} from '../src/features/settings/model.ts'
import {
  extensionState,
  initialChromeExtensionId,
  isAppCopyVersion,
  isValidChromeExtensionId,
  normalizeChromeExtensionId,
  pathToLoad,
  shortBrowserLabel,
  shownBrowsers,
} from '../src/features/settings/components/browser-extension.ts'
import {
  BrowserExtensionSection,
  type BrowserExtensionOps,
} from '../src/features/settings/components/BrowserExtensionSection.tsx'

const VALID_CHROME_ID = 'abcdefghijklmnopabcdefghijklmnop'
const OTHER_CHROME_ID = 'ponmlkjihgfedcbaponmlkjihgfedcba'
const VERSION = '0.2.0.41733'
const COPY = '/Users/al/Library/Application Support/Anclav/browser-extension'

/** A browser's status; `seenVersion` (heard from lately unless `seenLately`
 *  says not, `seenSilent`: open without a word) stands for `seen`. */
function browser(
  id: string,
  { seenVersion, seenLately = true, seenSilent = false, ...over }: Partial<BrowserHostStatus> & { seenVersion?: string; seenLately?: boolean; seenSilent?: boolean } = {},
): BrowserHostStatus {
  const labels: Record<string, string> = {
    chrome: 'Google Chrome', brave: 'Brave', chromium: 'Chromium', firefox: 'Firefox', edge: 'Microsoft Edge', zen: 'Zen',
  }
  const firefox = id === 'firefox' || id === 'zen'
  return {
    id, label: labels[id] ?? id, kind: firefox ? 'firefox' : 'chrome',
    installed: false, validWrapper: false, allowedId: null, present: false,
    seen: seenVersion === undefined ? null : { version: seenVersion, lately: seenLately, silent: seenSilent },
    extensionsPage: firefox ? 'about:debugging#/runtime/this-firefox' : id === 'edge' ? 'edge://extensions' : 'chrome://extensions',
    ...over,
  }
}

const set = { installed: true, validWrapper: true }

function makeStatus(overrides: Partial<NativeHostStatus> = {}): NativeHostStatus {
  return {
    cliReady: true,
    wrapperInstalled: false,
    extensionAvailable: true,
    extensionDisplayPath: '~/Library/Application Support/Anclav/browser-extension',
    extensionPath: COPY,
    firefoxManifestPath: `${COPY}/firefox/manifest.json`,
    extensionVersion: null,
    defaultExtensionId: 'cldmgddemipohbgefdbgjdemdgcoedcc',
    defaultFirefoxId: '{3f2a9c1e-7b4d-4e8a-9c21-5d6e7f8a9b0c}',
    allowedIds: [],
    browsers: [browser('chrome', { present: true }), browser('brave'), browser('chromium'), browser('firefox', { present: true })],
    ...overrides,
  }
}

function ops(over: Partial<BrowserExtensionOps> & { status?: NativeHostStatus } = {}): BrowserExtensionOps {
  const { status = makeStatus(), ...rest } = over
  return {
    nativeHostStatus: () => Promise.resolve(status),
    installNativeHost: () => Promise.resolve(status),
    uninstallNativeHost: () => Promise.resolve(makeStatus()),
    revealExtensionFolder: () => Promise.resolve(),
    openBrowserExtensions: () => Promise.resolve('page'),
    browserIcons: () => Promise.resolve([]),
    clipboardWrite: () => Promise.resolve(),
    ...rest,
  }
}

function rowOf(name: string): HTMLElement {
  const heading = screen.getByRole('heading', { level: 3, name: new RegExp(`^${name}`) })
  const row = heading.closest('[data-slot="settings-row"]')
  assert.ok(row instanceof HTMLElement, `no row for ${name}`)
  return row
}

describe('browser extension helpers and navigation', () => {
  it('validates and normalizes Chromium extension IDs strictly', () => {
    assert.equal(isValidChromeExtensionId(''), true)
    assert.equal(isValidChromeExtensionId(`  ${VALID_CHROME_ID}  `), true)
    assert.equal(isValidChromeExtensionId('a'.repeat(31)), false)
    assert.equal(isValidChromeExtensionId(`${'a'.repeat(31)}q`), false)
    assert.equal(normalizeChromeExtensionId('   '), null)
    assert.equal(normalizeChromeExtensionId(` ${VALID_CHROME_ID} `), VALID_CHROME_ID)
  })

  it('tells each browser’s state from its registration and the version it last talked in', () => {
    const current = makeStatus({ wrapperInstalled: true, extensionVersion: VERSION })
    const state = (b: BrowserHostStatus, s = current) => extensionState(b, s)
    assert.equal(state(browser('chrome', { ...set })), 'notAdded', 'never talked')
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION })), 'working')
    assert.equal(state(browser('chrome', { ...set, seenVersion: '0.2.0.1' })), 'updating')
    assert.equal(state(browser('chrome', { ...set, seenVersion: '0.2.0' })), 'elsewhere', 'loaded from the app bundle or a checkout')
    assert.equal(state(browser('chrome', { installed: true, seenVersion: VERSION })), 'repair', 'stale registration')
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION }), { ...current, wrapperInstalled: false }), 'repair')
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION }), { ...current, extensionVersion: null }), 'working')
    assert.equal(isAppCopyVersion(VERSION), true)
    assert.equal(isAppCopyVersion('0.2.0'), false)
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION, seenLately: false })), 'unused', 'not opened for a day: no fault')
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION, seenLately: false, seenSilent: true })), 'silent', 'open without a word: removed')
    assert.equal(state(browser('chrome', { ...set, seenVersion: VERSION, seenSilent: true })), 'silent', 'heard from today, but not while open since')
  })

  it('shows only the browsers installed here or seen, and the path each one asks for', () => {
    const status = makeStatus({
      browsers: [
        browser('chrome', { present: true }), browser('brave', { seenVersion: VERSION }), browser('chromium'),
        browser('firefox', { present: true }), browser('edge', { seenVersion: VERSION, seenLately: false }),
      ],
    })
    assert.deepEqual(shownBrowsers(status).map(b => b.id), ['chrome', 'brave', 'firefox'], 'one heard from long ago and not installed is gone')
    assert.equal(pathToLoad(browser('chrome'), status), COPY)
    assert.equal(pathToLoad(browser('firefox'), status), `${COPY}/firefox/manifest.json`)
    assert.equal(shortBrowserLabel(browser('chrome')), 'Chrome')
    const prefilled = makeStatus({ browsers: [browser('brave', { ...set, allowedId: VALID_CHROME_ID })] })
    assert.equal(initialChromeExtensionId(prefilled), VALID_CHROME_ID)
    assert.equal(initialChromeExtensionId(makeStatus()), 'cldmgddemipohbgefdbgjdemdgcoedcc')
  })

  it('places Browser extension inside Integrations & Labs under Environment and remaps #settings/extension', () => {
    const envGroup = SETTINGS_GROUPS.find(g => g.heading === 'Environment')
    assert.ok(envGroup)
    assert.ok(envGroup.items.some(i => i.id === 'integrations'))
    assert.equal(sectionFromHash('#settings/extension'), 'integrations')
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
  it('shows one row per installed browser with its state and one action, and no jargon up front', async () => {
    const status = makeStatus({
      wrapperInstalled: true,
      extensionVersion: VERSION,
      browsers: [
        browser('chrome', { ...set, present: true, seenVersion: VERSION }),
        browser('brave', { installed: true, present: true, seenVersion: VERSION }),
        browser('chromium', { ...set, present: true, seenVersion: '0.2.0.1' }),
        browser('firefox', { ...set, present: true }),
      ],
    })
    renderUi(h(BrowserExtensionSection, { ops: ops({ status }) }))
    assert.ok(await screen.findByRole('heading', { level: 2, name: 'Browser extension' }))
    assert.equal(screen.queryByText('Preview'), null)

    assert.ok(within(rowOf('Google Chrome')).getByText('Works'))
    assert.ok(within(rowOf('Google Chrome')).getByText('Updates itself together with anclav.'))
    assert.equal(within(rowOf('Google Chrome')).queryByRole('button'), null, 'nothing to do')
    assert.ok(within(rowOf('Brave')).getByText('Needs repair'))
    assert.ok(within(rowOf('Brave')).getByRole('button', { name: 'Repair' }))
    assert.ok(within(rowOf('Chromium')).getByText('Updating'))
    assert.ok(within(rowOf('Firefox')).getByText('Not added'))
    assert.ok(within(rowOf('Firefox')).getByRole('button', { name: 'Add to Firefox' }))
    assert.ok(screen.getByText('Click the anclav icon in your browser toolbar to transfer a session.'))

    const section = screen.getByRole('heading', { level: 2, name: 'Browser extension' }).closest('section')
    assert.ok(section)
    const visible = section.textContent ?? ''
    for (const jargon of ['Native Messaging', 'manifest', 'unpacked', ' ID']) {
      assert.equal(visible.includes(jargon), false, `«${jargon}» shows before «More»`)
    }
  })

  it('adds the extension: sets the helper up, opens the page, copies the path, shows the steps, and notices it', async () => {
    const opened: string[] = []
    let installs = 0
    let talked = false
    const before = makeStatus()
    const installed = makeStatus({ wrapperInstalled: true, extensionVersion: VERSION, browsers: before.browsers.map(b => ({ ...b, ...set })) })
    const seen = { ...installed, browsers: installed.browsers.map(b => (b.id === 'chrome' ? { ...b, seen: { version: VERSION, lately: true, silent: false } } : b)) }
    const copied: string[] = []
    renderUi(h(BrowserExtensionSection, {
      ops: ops({
        nativeHostStatus: () => Promise.resolve(installs === 0 ? before : talked ? seen : installed),
        installNativeHost: (cid, fid) => {
          installs += 1
          assert.deepEqual([cid, fid], ['cldmgddemipohbgefdbgjdemdgcoedcc', null])
          return Promise.resolve(installed)
        },
        openBrowserExtensions: id => { opened.push(id); return Promise.resolve('page') },
        clipboardWrite: text => { copied.push(text); return Promise.resolve() },
      }),
    }))
    await userClick(await screen.findByRole('button', { name: 'Add to Chrome' }))
    await waitFor(() => assert.ok(screen.getByText('Chrome is open at its extensions page. The path is copied.')))
    assert.deepEqual(opened, ['chrome'])
    assert.deepEqual(copied, [COPY], 'the path, after the browser opened at its page')
    const steps = within(rowOf('Google Chrome')).getAllByRole('listitem').map(li => li.textContent)
    assert.equal(steps.length, 3)
    assert.ok(steps[0]?.includes('Developer mode'))
    assert.ok(steps[1]?.includes('Load unpacked'))
    assert.equal(screen.queryByRole('button', { name: 'Copy address' }), null)

    await userClick(screen.getByRole('button', { name: 'Copy path' }))
    await userClick(screen.getByRole('button', { name: 'Open the page again' }))
    await waitFor(() => assert.deepEqual(opened, ['chrome', 'chrome']))
    await waitFor(() => assert.equal(copied.length, 3))

    talked = true
    await waitFor(() => assert.ok(within(rowOf('Google Chrome')).getByText('Works')), { timeout: 5000 })
    assert.equal(screen.queryByRole('listitem'), null, 'the steps go once it is in')
  })

  it('when the browser only opens, copies its page’s address and makes pasting it the first step', async () => {
    const copied: string[] = []
    let answer: (opened: 'page' | 'browser') => void = () => {}
    const status = makeStatus({ browsers: [browser('brave', { present: true, extensionsPage: 'brave://extensions' })] })
    renderUi(h(BrowserExtensionSection, {
      ops: ops({
        status,
        openBrowserExtensions: () => new Promise(resolve => { answer = resolve }),
        clipboardWrite: text => { copied.push(text); return Promise.resolve() },
      }),
    }))
    await userClick(await screen.findByRole('button', { name: 'Add to Brave' }))
    assert.ok(await screen.findByText('Opening Brave…'), 'a visible wait while macOS may ask')
    await act(async () => { answer('browser') })
    assert.ok(await screen.findByText('Brave is open but cannot be sent to its extensions page: its address is copied.'))
    assert.deepEqual(copied, ['brave://extensions'])
    const steps = within(rowOf('Brave')).getAllByRole('listitem').map(li => li.textContent ?? '')
    assert.equal(steps.length, 4)
    assert.ok(steps[0].includes('paste the address'))
    assert.ok(steps[3].startsWith('Click “Copy path”'), 'the path is copied by hand then')
    await userClick(screen.getByRole('button', { name: 'Copy address' }))
    await waitFor(() => assert.deepEqual(copied, ['brave://extensions', 'brave://extensions']))
  })

  it('offers to add again an extension silent while its browser is open', async () => {
    const status = makeStatus({
      wrapperInstalled: true,
      extensionVersion: VERSION,
      browsers: [browser('chrome', { ...set, present: true, seenVersion: VERSION, seenLately: false, seenSilent: true })],
    })
    renderUi(h(BrowserExtensionSection, { ops: ops({ status }) }))
    assert.ok(await screen.findByText('Not responding'))
    assert.ok(within(rowOf('Google Chrome')).getByText('Chrome is open, but its extension has not talked to anclav. If it was removed, add it again.'))
    assert.ok(within(rowOf('Google Chrome')).getByRole('button', { name: 'Add again' }))
  })

  it('names a browser not opened for a day as unused, not as a fault', async () => {
    const status = makeStatus({
      wrapperInstalled: true,
      extensionVersion: VERSION,
      browsers: [browser('chrome', { ...set, present: true, seenVersion: VERSION, seenLately: false })],
    })
    renderUi(h(BrowserExtensionSection, { ops: ops({ status }) }))
    assert.ok(await screen.findByText('Not used lately'))
    const row = rowOf('Google Chrome')
    assert.ok(within(row).getByText('Not heard from for over a day, most likely because Chrome has not been open since. It checks in again when it starts.'))
    assert.equal(within(row).queryByText('Not responding'), null)
    // Adding again stays at hand, as the quiet button.
    const again = within(row).getByRole('button', { name: 'Add again' })
    assert.ok(again.className.includes('border-transparent') && !again.className.includes('border-input'))
  })

  it('tells Firefox’s own steps and says plainly it forgets the extension on close', async () => {
    const status = makeStatus({ wrapperInstalled: true, extensionVersion: VERSION, browsers: [browser('firefox', { ...set, present: true, seenVersion: VERSION })] })
    renderUi(h(BrowserExtensionSection, { ops: ops({ status, openBrowserExtensions: () => Promise.reject(new Error('no')) }) }))
    assert.ok(await screen.findByText('Firefox removes it when it closes: add it again after a restart.'))
    await userClick(within(rowOf('Firefox')).getByRole('button', { name: 'Add again' }))
    await waitFor(() => assert.ok(screen.getByText('Open Firefox: the address of its extensions page is copied.')))
    assert.ok(screen.getByText('about:debugging#/runtime/this-firefox'), 'the address, # and all')
    const steps = within(rowOf('Firefox')).getAllByRole('listitem').map(li => li.textContent)
    assert.equal(steps.length, 3)
    assert.ok(steps[1]?.includes('Load Temporary Add-on…'))
  })

  it('keeps the developer details, the Chrome ID and removal under «More»', async () => {
    const installs: Array<[string | null, string | null]> = []
    let removed = 0
    let revealed = 0
    const status = makeStatus({ wrapperInstalled: true, extensionVersion: VERSION, browsers: [browser('chrome', { ...set, present: true, allowedId: VALID_CHROME_ID, seenVersion: VERSION })] })
    renderUi(h(BrowserExtensionSection, {
      ops: ops({
        status,
        installNativeHost: (cid, fid) => { installs.push([cid, fid]); return Promise.resolve(status) },
        uninstallNativeHost: () => { removed += 1; return Promise.resolve(makeStatus()) },
        revealExtensionFolder: () => { revealed += 1; return Promise.resolve() },
      }),
    }))
    await userClick(await screen.findByRole('button', { name: 'More' }))
    assert.ok(screen.getByText(/Native Messaging/))
    assert.ok(screen.getByText(VERSION))
    const input = screen.getByLabelText('Chrome / Brave extension ID') as HTMLInputElement
    assert.equal(input.value, VALID_CHROME_ID)
    await act(async () => { fireEvent.change(input, { target: { value: 'bad-id' } }) })
    assert.ok(screen.getByText('Enter 32 lowercase letters from a to p, or leave empty.'))
    assert.equal((screen.getByRole('button', { name: 'Apply' }) as HTMLButtonElement).disabled, true)
    await act(async () => { fireEvent.change(input, { target: { value: `  ${OTHER_CHROME_ID}  ` } }) })
    await userClick(screen.getByRole('button', { name: 'Apply' }))
    await waitFor(() => assert.deepEqual(installs, [[OTHER_CHROME_ID, null]]))
    await userClick(screen.getByRole('button', { name: 'Reveal folder' }))
    await waitFor(() => assert.equal(revealed, 1))
    await userClick(screen.getByRole('button', { name: 'Disconnect all browsers' }))
    await waitFor(() => {
      assert.equal(removed, 1)
      assert.ok(within(rowOf('Google Chrome')).getByText('Not added'))
    })
  })

  it('lists every extension ID let in under «More» and removes one that is not anclav’s own', async () => {
    const installs: Array<[string | null, string | null]> = []
    const own = 'cldmgddemipohbgefdbgjdemdgcoedcc'
    const status = makeStatus({
      wrapperInstalled: true,
      browsers: [browser('chrome', { ...set, present: true, allowedId: OTHER_CHROME_ID })],
      allowedIds: [
        { id: OTHER_CHROME_ID, kind: 'chrome', own: false },
        { id: own, kind: 'chrome', own: true },
        { id: VALID_CHROME_ID, kind: 'chrome', own: false },
      ],
    })
    renderUi(h(BrowserExtensionSection, {
      ops: ops({ status, installNativeHost: (cid, fid) => { installs.push([cid, fid]); return Promise.resolve(status) } }),
    }))
    await userClick(await screen.findByRole('button', { name: 'More' }))
    const list = screen.getByText('Extensions the browsers let reach anclav:').parentElement
    assert.ok(list)
    const items = within(list).getAllByRole('listitem')
    assert.equal(items.length, 3)
    assert.equal(within(items[1]).queryByRole('button'), null, 'anclav’s own stays')
    // A leftover id goes; the custom one in use is kept.
    await userClick(within(items[2]).getByRole('button', { name: 'Remove' }))
    await waitFor(() => assert.deepEqual(installs, [[OTHER_CHROME_ID, null]]))
    // The custom one in use goes back to anclav’s own.
    await userClick(within(items[0]).getByRole('button', { name: 'Remove' }))
    await waitFor(() => assert.deepEqual(installs[1], [null, null]))
    assert.equal((screen.getByLabelText('Chrome / Brave extension ID') as HTMLInputElement).value, own)
  })

  it('shows each browser’s own icon, a quiet square while they load and a plain one when it has none', async () => {
    let give: (icons: { id: string; iconDataUrl: string }[]) => void = () => {}
    const icons = new Promise<{ id: string; iconDataUrl: string }[]>(resolve => { give = resolve })
    const status = makeStatus({ browsers: [browser('edge', { present: true }), browser('zen', { present: true })] })
    renderUi(h(BrowserExtensionSection, { ops: ops({ status, browserIcons: () => icons }) }))
    await screen.findByRole('heading', { level: 3, name: /^Microsoft Edge/ })
    const edgeRow = rowOf('Microsoft Edge')
    assert.ok(edgeRow.querySelector('[data-slot="skeleton"]'), 'loading shows a placeholder, not nothing')
    await act(async () => { give([{ id: 'edge', iconDataUrl: 'data:image/png;base64,AAAA' }]) })
    await waitFor(() => assert.equal(rowOf('Microsoft Edge').querySelector('img')?.getAttribute('src'), 'data:image/png;base64,AAAA'))
    assert.equal(rowOf('Zen').querySelector('img'), null)
    assert.ok(rowOf('Zen').querySelector('svg'), 'a browser without an icon gets the plain one')
    assert.ok(within(rowOf('Zen')).getByText('Zen keeps it only until it closes.'))
    assert.ok(within(rowOf('Microsoft Edge')).getByRole('button', { name: 'Add to Microsoft Edge' }))
  })

  it('says so when no browser is installed, shows an install error, and stops without the CLI', async () => {
    const none = makeStatus({ browsers: [browser('chrome'), browser('firefox')] })
    const view = renderUi(h(BrowserExtensionSection, { ops: ops({ status: none }) }))
    assert.ok(await screen.findByText('No supported browser found'))
    view.unmount()

    const failing = renderUi(h(BrowserExtensionSection, {
      ops: ops({ installNativeHost: () => Promise.reject(new CoreError({ kind: 'invalid', code: 'nativeHostValue', params: { why: 'chromeId' } })) }),
    }))
    await userClick(await screen.findByRole('button', { name: 'Add to Chrome' }))
    assert.ok(await screen.findByText('A Chrome extension ID must be 32 lowercase letters from a to p.'))
    failing.unmount()

    renderUi(h(BrowserExtensionSection, { ops: ops({ status: makeStatus({ cliReady: false }) }) }))
    const add = await screen.findByRole('button', { name: 'Add to Chrome' }) as HTMLButtonElement
    assert.equal(add.disabled, true)
    assert.ok(screen.getByText('The anclav CLI binary is missing. Reinstall the app before installing the helper.'))
  })
})
