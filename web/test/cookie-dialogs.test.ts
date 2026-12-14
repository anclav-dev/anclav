/* Unit & UI tests for live cookie export, previewed cookie import, >500-domain
   include/exclude filtering, token cleanup, live browserRunning updates,
   fingerprint snapshot copy, and stopped-VM guidance. */
import './dom.ts'
import assert from 'node:assert/strict'
import { createElement as h } from 'react'
import { afterEach, describe, it } from 'node:test'
import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react'

import { BrowserDataSection } from '../src/features/profile/BrowserDataSection.tsx'
import {
  buildDomainFilters, hasSelectedCookies, osDisplayName, selectedCookieCount, selectedDomainList,
} from '../src/features/profile/cookie-dialog-model.ts'
import { CookieExportDialog } from '../src/features/profile/CookieExportDialog.tsx'
import { CookieImportDialog } from '../src/features/profile/CookieImportDialog.tsx'
import {
  api, type BrowserSettingsView, type BrowserWindowState, type CookieExportPreview, type CookieImportPreview,
} from '../src/shared/api.ts'
import { renderUi } from './render.ts'

const savedApi = {
  previewCookieImport: api.previewCookieImport,
  commitCookieImport: api.commitCookieImport,
  discardCookieSession: api.discardCookieSession,
  prepareCookieExport: api.prepareCookieExport,
  saveCookieExport: api.saveCookieExport,
  copyBrowserExport: api.copyBrowserExport,
  clearBrowserData: api.clearBrowserData,
  onBrowserState: api.onBrowserState,
}

afterEach(() => {
  cleanup()
  Object.assign(api, savedApi)
})

const SAMPLE_PREVIEW: CookieImportPreview = {
  token: 'tok-import-1',
  fileName: 'session.json',
  format: 'session_bundle',
  totalCookies: 10,
  droppedEntries: 2,
  expiredCount: 1,
  domains: [
    { domain: 'alpha.example', count: 7 },
    { domain: 'beta.example', count: 3 },
  ],
  omittedDomains: 0,
  fingerprint: {
    os: 'macos',
    userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15)',
    screen: [1440, 900],
    timezone: 'Europe/Berlin',
    locale: 'de-DE',
    cores: 8,
    webglVendor: 'Apple',
    webglRenderer: 'Apple M2',
    exitCountry: 'DE',
  },
  browserRunning: true,
}

const SAMPLE_EXPORT: CookieExportPreview = {
  token: 'tok-export-1',
  totalCookies: 9,
  domains: [
    { domain: 'github.com', count: 5 },
    { domain: 'claude.ai', count: 4 },
  ],
  omittedDomains: 0,
  snapshot: {
    os: 'linux',
    userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:135.0) Gecko/20100101 Firefox/135.0',
    screen: [1920, 1080],
    availScreen: [1920, 1040],
    timezone: 'Europe/Berlin',
    locale: 'de-DE',
    languages: ['de-DE', 'de'],
    cores: 4,
    webglVendor: null,
    webglRenderer: null,
    hostname: 'box-01',
    arch: 'x86_64',
    exitCountry: 'DE',
  },
}

const DUMMY_VIEW = {} as BrowserSettingsView

describe('cookie domain helpers', () => {
  it('filters selected domains, preserves omitted >500 domains in exclude mode, and maps OS names', () => {
    const domains = SAMPLE_EXPORT.domains
    assert.deepEqual(selectedDomainList(domains, new Set()), ['github.com', 'claude.ai'])
    assert.equal(selectedCookieCount(domains, new Set()), 9)
    assert.deepEqual(selectedDomainList(domains, new Set(['claude.ai'])), ['github.com'])
    assert.equal(selectedCookieCount(domains, new Set(['claude.ai'])), 5)

    // When omittedDomains > 0 and user started from All, unchecking 1 domain uses excludedDomains.
    assert.deepEqual(buildDomainFilters(domains, new Set(['claude.ai']), true, 42), {
      selectedDomains: null,
      excludedDomains: ['claude.ai'],
    })
    assert.equal(hasSelectedCookies(domains, new Set(['github.com', 'claude.ai']), true, 42), true)

    // After Select none (includeOmitted = false), checking 1 domain uses selectedDomains.
    assert.deepEqual(buildDomainFilters(domains, new Set(['claude.ai']), false, 42), {
      selectedDomains: ['github.com'],
      excludedDomains: null,
    })
    assert.equal(hasSelectedCookies(domains, new Set(['github.com', 'claude.ai']), false, 42), false)

    assert.equal(osDisplayName('macos'), 'macOS')
    assert.equal(osDisplayName('windows'), 'Windows')
    assert.equal(osDisplayName('linux'), 'Linux')
  })
})

describe('BrowserDataSection', () => {
  it('explains stopped state while keeping browser & device info copy enabled', async () => {
    let copiedArgs: unknown[] | null = null
    api.copyBrowserExport = async (...args) => {
      copiedArgs = args
      return 0
    }

    renderUi(h(BrowserDataSection, { id: 'p1', running: false, browserRunning: false, onView: () => {} }))

    assert.ok(screen.getByText('Start the machine to import or export browser cookies.'))
    assert.equal((screen.getByRole('button', { name: 'Import…' }) as HTMLButtonElement).disabled, true)
    assert.equal((screen.getByRole('button', { name: 'Export…' }) as HTMLButtonElement).disabled, true)

    const copyBtn = screen.getByRole('button', { name: 'Copy device & browser info' }) as HTMLButtonElement
    assert.equal(copyBtn.disabled, false)
    fireEvent.click(copyBtn)
    await waitFor(() => assert.deepEqual(copiedArgs, ['p1', null, null, null, null, true]))
  })

  it('tracks live onBrowserState updates and always passes closeBrowserIfOpen=true on clear', async () => {
    let listener: ((s: BrowserWindowState) => void) | null = null
    let clearCall: unknown[] | null = null
    api.onBrowserState = fn => {
      listener = fn
      return () => { listener = null }
    }
    api.clearBrowserData = async (...args) => { clearCall = args }

    renderUi(h(BrowserDataSection, { id: 'p1', running: true, browserRunning: false, onView: () => {} }))
    assert.equal((screen.getByRole('button', { name: 'Import…' }) as HTMLButtonElement).disabled, false)
    assert.equal((screen.getByRole('button', { name: 'Export…' }) as HTMLButtonElement).disabled, false)

    // Simulate browser starting while user stays on the Browser tab.
    act(() => { listener?.({ id: 'p1', name: 'Work', run: 2, failed: null }) })

    fireEvent.click(screen.getByRole('button', { name: 'Clear data…' }))
    fireEvent.click(await screen.findByText('Cache'))
    const confirmBtn = await screen.findByRole('button', { name: 'Close browser and clear' })
    fireEvent.click(confirmBtn)
    await waitFor(() => assert.deepEqual(clearCall, ['p1', ['cache'], true]))
  })
})

describe('CookieImportDialog', () => {
  it('commits filtered domains with closeBrowserIfOpen=true and does not double-discard after commit', async () => {
    let commitCall: unknown[] | null = null
    let committedView: BrowserSettingsView | null = null
    let discarded: string[] = []
    let closed = false
    api.commitCookieImport = async (...args) => {
      commitCall = args
      return { cookies: 7, dropped: 2, alignedFields: ['timezone'], view: DUMMY_VIEW }
    }
    api.discardCookieSession = async tok => { discarded.push(tok) }

    const { unmount } = renderUi(h(CookieImportDialog, {
      profileId: 'p1',
      preview: SAMPLE_PREVIEW,
      browserRunning: false,
      onClose: () => { closed = true },
      onCommitted: v => { committedView = v },
    }))

    assert.ok(screen.getByText('session.json'))
    assert.ok(screen.getByText('alpha.example'))
    assert.ok(screen.getByText('beta.example'))
    assert.ok(screen.getByText('The browser will close briefly while cookies are imported.'))

    fireEvent.click(screen.getByText('beta.example'))
    fireEvent.click(screen.getByRole('button', { name: 'Import cookies' }))

    await waitFor(() => assert.ok(commitCall !== null))
    assert.deepEqual(commitCall, ['p1', 'tok-import-1', ['alpha.example'], null, true, true])
    assert.equal(committedView, DUMMY_VIEW)
    assert.equal(closed, true)

    unmount()
    assert.deepEqual(discarded, [])
  })

  it('discards uncommitted token on unmount (profile switch / tab leave)', async () => {
    const discarded: string[] = []
    api.discardCookieSession = async tok => { discarded.push(tok) }

    const { unmount } = renderUi(h(CookieImportDialog, {
      profileId: 'p1',
      preview: { ...SAMPLE_PREVIEW, token: 'tok-unmount-1' },
      browserRunning: false,
      onClose: () => {},
      onCommitted: () => {},
    }))

    unmount()
    await waitFor(() => assert.deepEqual(discarded, ['tok-unmount-1']))
  })
})

describe('CookieExportDialog', () => {
  it('passes profileId on save, uses excludedDomains when >500 domains are omitted, and copies snapshot', async () => {
    let savedCall: unknown[] | null = null
    const copyCalls: unknown[][] = []
    let discardedToken: string | null = null
    api.prepareCookieExport = async () => ({ ...SAMPLE_EXPORT, omittedDomains: 15 })
    api.saveCookieExport = async (...args) => {
      savedCall = args
      return 20
    }
    api.copyBrowserExport = async (...args) => {
      copyCalls.push(args)
      return args[1] ? 20 : 0
    }
    api.discardCookieSession = async tok => { discardedToken = tok }

    const { unmount } = renderUi(h(CookieExportDialog, { profileId: 'p1', open: true, onClose: () => {} }))

    await waitFor(() => assert.ok(screen.getByText('github.com')))
    assert.ok(screen.getByText('claude.ai'))
    assert.ok(screen.getByText('+15 more domains included (not listed)'))
    assert.ok(screen.getByText('box-01 (x86_64)'))

    // Uncheck claude.ai with omittedDomains > 0 -> excludedDomains = ['claude.ai'] (preserves domains 501+!).
    fireEvent.click(screen.getByText('claude.ai'))

    fireEvent.click(screen.getByRole('button', { name: 'Copy browser & device' }))
    await waitFor(() => assert.equal(copyCalls.length, 1))
    assert.deepEqual(copyCalls[0], ['p1', null, null, null, null, true])

    fireEvent.click(screen.getByRole('button', { name: 'Copy export' }))
    await waitFor(() => assert.equal(copyCalls.length, 2))
    assert.deepEqual(copyCalls[1], ['p1', 'tok-export-1', 'bundle', null, ['claude.ai'], true])

    fireEvent.click(screen.getByRole('button', { name: 'Save to file…' }))
    await waitFor(() => assert.ok(savedCall !== null))
    assert.deepEqual(savedCall, [
      'p1',
      'tok-export-1',
      'bundle',
      null,
      ['claude.ai'],
      true,
      'Cookies sign in to accounts: keep the file to yourself',
    ])

    unmount()
    await waitFor(() => assert.equal(discardedToken, 'tok-export-1'))
  })
})
