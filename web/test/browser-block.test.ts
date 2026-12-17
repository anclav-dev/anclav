/* The profile's «Browser» block (variant B3) and the browser's open tabs: the
   state in plain words, the notice of a page a program asks for, and the
   tabs — at most five, the rest unfolded in place, each with the icon the
   browser shows for it or a plain window. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, hintText, renderUi, userClick, waitFor, within } from './render.ts'
import { ControlHubBrowserSection } from '../src/features/profile/ControlHubBrowserSection.tsx'
import { browserStanding, tabMark, tabPlace, tabTitle } from '../src/features/profile/browser-block.ts'
import { api, type BrowserTabs, type ProfileDetail } from '../src/shared/api.ts'
import { onProfileBrowserPage } from '../src/shared/browser-pages.ts'
import { profileSummary, refreshProfiles } from '../src/shared/profiles-store.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'

const saved = { browserTabs: api.browserTabs, listProfiles: api.listProfiles }
afterEach(() => {
  Object.assign(api, saved)
  setLangForTests('en')
})

const DOT = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='

function profile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'bb-1', name: 'Work', state: 'running', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready',
    agentsEnabled: false, personaEnabled: true, vaultEnabled: true, components: ['browser'],
    device: {
      hostname: 'workstation-7', user: 'dev', cpu: 'neoverse-n1', timezone: 'Europe/Berlin', locale: 'de_DE.UTF-8',
      mac: '52:54:00:11:22:33', machineId: '11223344556677889900aabbccddeeff', diskSerial: 'bbdisk01',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false }, exitPin: { mode: 'off' },
    sshAlias: 'anclav-bb-1', sshConfigEnabled: true, location: 'local', encrypted: false,
    hostBuildEnabled: false, hostBuildMode: 'off', stale: false, exitChanged: false, outdated: false,
    privacy: { presets: [], blocked: [] }, ports: [],
    ...overrides,
  }
}

const SEVEN: BrowserTabs = {
  tabs: [
    { title: 'antigravity / web-shop', url: 'https://github.com/antigravity/web-shop', icon: DOT, active: true, sleeping: false },
    { title: 'Shop', url: 'http://localhost:5173/', icon: DOT, active: false, sleeping: false },
    { title: 'asyncio', url: 'https://docs.python.org/3/library/asyncio.html', active: false, sleeping: true },
    { title: '', url: 'https://example.org/', active: false, sleeping: false },
    { title: 'Pulls', url: 'https://github.com/pulls', icon: 'https://github.com/favicon.ico', active: false, sleeping: false },
    { title: 'Six', url: 'https://six.example/', active: false, sleeping: false },
    { title: 'Seven', url: 'https://seven.example/', active: false, sleeping: false },
  ],
  total: 7,
}

describe('the browser block', () => {
  it('says how the browser stands in plain words, never «Ready»', () => {
    const p = profile()
    assert.equal(browserStanding({ ...p, browserOpen: true }, true).word, 'Running')
    assert.equal(browserStanding(p, true).word, 'Closed')
    assert.equal(browserStanding({ ...p, browserClosedIdle: 20 }, true).word, 'Closed after going unused · 20 min without use')
    assert.equal(browserStanding({ ...p, browserClosedIdle: 0 }, true).word, 'Closed after going unused')
    assert.equal(browserStanding({ ...p, browserFailed: true }, true).word, 'Closed with an error')
    assert.equal(browserStanding({ ...p, browserFailed: true }, true).tone, 'broken')
    assert.equal(browserStanding({ ...p, state: 'stopped' }, false).word, 'The machine is off')
    assert.equal(browserStanding({ ...p, browserCap: 'needsRestart' }, true).word, 'Restart to enable')
    setLangForTests('ru', ru)
    assert.equal(browserStanding({ ...p, browserOpen: true }, true).word, 'Работает')
    assert.equal(browserStanding(p, true).word, 'Закрыт')
    assert.equal(browserStanding({ ...p, browserClosedIdle: 20 }, true).word, 'Закрыт из-за бездействия · 20 мин без действий')
    assert.equal(browserStanding({ ...p, browserFailed: true }, true).word, 'Закрылся с ошибкой')
    assert.equal(browserStanding({ ...p, state: 'stopped' }, false).word, 'Машина выключена')
  })

  it('names each way in on hover and keeps what sites see for Identity', async () => {
    const view = renderUi(h(ControlHubBrowserSection, { profile: profile({ browserOpen: true }), running: true, onOpen: () => {} }))
    const block = within(view.container)
    assert.equal(block.getByRole('heading', { name: 'Browser' }).textContent, 'Browser')
    for (const name of ['Vault', 'Session transfer', 'Identity', 'Browser settings']) {
      assert.equal(await hintText(block.getByRole('button', { name })), name)
    }
    assert.ok(!view.container.textContent?.includes('workstation-7'))
    assert.ok(!view.container.querySelector('.lucide-compass'), 'no compass on «Open»')
    view.unmount()
  })

  it('shows a page a program asks for, and «Show» opens the browser', async () => {
    const opened: string[] = []
    const stop = onProfileBrowserPage(id => opened.push(id))
    const view = renderUi(h(ControlHubBrowserSection, {
      profile: profile({ browserWaiting: true, browserPage: 'https://accounts.example/o/oauth2/auth' }),
      running: true, onOpen: () => {},
    }))
    const notice = view.container.querySelector('[data-browser-page-waits]')
    assert.ok(notice?.textContent?.includes('A program in the machine asks to open a page'))
    assert.ok(notice?.textContent?.includes('accounts.example'))
    await userClick(within(notice as HTMLElement).getByRole('button', { name: 'Show' }))
    assert.deepEqual(opened, ['bb-1'])
    stop()
    view.unmount()
  })
})

describe('the browser\'s open tabs', () => {
  it('lists five, unfolds the rest in place and folds them back', async () => {
    const asked: string[] = []
    api.browserTabs = async id => { asked.push(id); return SEVEN }
    const view = renderUi(h(ControlHubBrowserSection, {
      profile: profile({ browserOpen: true, browserTabs: 3 }), running: true, onOpen: () => {},
    }))
    await waitFor(() => assert.equal(view.container.querySelectorAll('[data-browser-tab]').length, 5))
    assert.deepEqual(asked, ['bb-1'])
    const rows = [...view.container.querySelectorAll('[data-browser-tab]')]
    assert.ok(rows[0].textContent?.includes('antigravity / web-shop') && rows[0].textContent.includes('github.com'))
    assert.ok(rows[0].textContent?.endsWith('active'))
    assert.ok(rows[2].textContent?.endsWith('asleep'))
    assert.ok(rows[3].textContent?.includes('example.org'), 'no title: where it is')
    assert.equal(rows[0].querySelector('img')?.getAttribute('src'), DOT, 'the icon the browser shows')
    assert.equal(rows[2].querySelector('img'), null, 'none: a plain window')
    assert.equal(rows[4].querySelector('img'), null, 'an address is never fetched')
    await userClick(within(view.container).getByRole('button', { name: '2 more tabs' }))
    assert.equal(view.container.querySelectorAll('[data-browser-tab]').length, 7)
    await userClick(within(view.container).getByRole('button', { name: 'Collapse' }))
    assert.equal(view.container.querySelectorAll('[data-browser-tab]').length, 5)
    view.unmount()
  })

  it('asks for nothing while the browser is closed, told nothing yet, or the machine is off', async () => {
    let asked = 0
    api.browserTabs = async () => { asked += 1; return SEVEN }
    for (const [p, running] of [
      [profile({ browserTabs: 3 }), true],
      [profile({ browserOpen: true }), true],
      [profile({ state: 'stopped', browserOpen: true, browserTabs: 3 }), false],
    ] as const) {
      const view = renderUi(h(ControlHubBrowserSection, { profile: p, running, onOpen: () => {} }))
      await new Promise(resolve => setTimeout(resolve, 20))
      assert.equal(view.container.querySelector('[data-browser-tabs]'), null)
      view.unmount()
    }
    assert.equal(asked, 0)
  })

  it('words a tab row and counts the rest in Russian', () => {
    setLangForTests('ru', ru)
    assert.equal(tabPlace('http://localhost:5173/x'), 'localhost:5173')
    assert.equal(tabPlace('about:newtab'), 'about:newtab')
    assert.equal(tabTitle({ title: ' ', url: 'https://docs.example/a', active: false, sleeping: false }), 'docs.example')
    assert.equal(tabMark({ title: 't', url: 'u', active: false, sleeping: true }), 'спит')
    assert.equal(tabMark({ title: 't', url: 'u', active: true, sleeping: false }), 'активна')
  })
})

describe('the block follows the profile\'s row', () => {
  it('takes the browser from the row as it is now, never from older details', async () => {
    let asked = 0
    api.browserTabs = async () => { asked += 1; return SEVEN }
    // The details were read while the browser ran; the row says it closed.
    const details = profile({ id: 'bb-row', browserOpen: true, browserTabs: 3 })
    const row = profile({ id: 'bb-row' })
    api.listProfiles = async () => [row]
    refreshProfiles()
    await waitFor(() => assert.ok(profileSummary('bb-row'), 'the list has its row, as before any page shows'))
    const view = renderUi(h(ControlHubBrowserSection, { profile: details, running: true, onOpen: () => {} }))
    await waitFor(() => assert.equal(view.container.querySelector('[data-browser-state]')?.textContent, 'Closed'))
    assert.equal(view.container.querySelector('[data-browser-tabs]'), null, 'no tabs of a closed browser')
    api.listProfiles = async () => [{ ...row, browserClosedIdle: 20 }]
    refreshProfiles()
    await waitFor(() => assert.equal(view.container.querySelector('[data-browser-state]')?.textContent, 'Closed after going unused · 20 min without use'))
    assert.equal(asked, 0)
    view.unmount()
  })

  it('shows nothing when the first list cannot be read', async () => {
    api.browserTabs = async () => { throw new Error('gone') }
    const view = renderUi(h(ControlHubBrowserSection, {
      profile: profile({ id: 'bb-fail', browserOpen: true, browserTabs: 2 }), running: true, onOpen: () => {},
    }))
    await waitFor(() => assert.equal(view.container.querySelector('[data-browser-tabs]'), null))
    await new Promise(resolve => setTimeout(resolve, 20))
    assert.equal(view.container.querySelector('[data-slot="rows-skeleton"]'), null, 'no skeleton left behind')
    view.unmount()
  })
})
