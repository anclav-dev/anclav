/* Unit tests for Session Transfer v2: comparison rules, proxy country ranking,
   address routing (`#transfer/<id>`), and `TransferAccountDialog` states. */
import './dom.ts'
import assert from 'node:assert/strict'
import { createElement as h } from 'react'
import { afterEach, describe, it } from 'node:test'
import { cleanup, fireEvent, screen } from '@testing-library/react'

import { addressFromHash, transferHash } from '../src/app/tabs.ts'
import { SessionTransferPage } from '../src/features/transfer/SessionTransferPage.tsx'
import {
  compareTransferToProfile,
  formatExitSummary,
  isHelperConnected,
  pickInitialProfileId,
  rankProxiesForCountry,
} from '../src/features/transfer/transfer-compare.ts'
import { TransferAccountDialog } from '../src/features/transfer/TransferAccountDialog.tsx'
import { TransferExistingPanel } from '../src/features/transfer/TransferExistingPanel.tsx'
import { api, type ProfileDetail, type SavedProxyView, type TransferHints, type TransferProfileSnapshot } from '../src/shared/api.ts'
import { renderUi } from './render.ts'

afterEach(() => cleanup())

const SAMPLE_HINTS: TransferHints = {
  os: 'macos',
  language: 'en-US',
  timezone: 'Europe/Berlin',
  screen: [1920, 1080],
  cores: 8,
  userAgent: 'Mozilla/5.0',
  inferredCountry: 'DE',
}

function snapshot(overrides: Partial<TransferProfileSnapshot> = {}): TransferProfileSnapshot {
  return {
    id: 'p1',
    name: 'Work',
    state: 'running',
    location: 'local',
    hasBrowser: true,
    browserCap: 'ready',
    personaEnabled: true,
    exitKind: 'socks5',
    exitCountry: 'DE',
    exitLabel: 'Frankfurt',
    os: 'macos',
    screen: [1920, 1080],
    language: 'en-US',
    timezone: 'Europe/Berlin',
    ...overrides,
  }
}

describe('session transfer comparison & routing', () => {
  it('routes #transfer/<id> and optional profile preselection', () => {
    const id = '0123456789abcdef0123456789abcdef'
    assert.equal(transferHash(id), `#transfer/${id}`)
    assert.equal(transferHash(id, 'work-1'), `#transfer/${id}/work-1`)
    assert.deepEqual(addressFromHash(`#transfer/${id}`, false), {
      tab: 'overview', profile: null, view: null, transfer: id, transferProfile: null,
    })
    assert.deepEqual(addressFromHash(`#transfer/${id}/work-1`, false), {
      tab: 'overview', profile: null, view: null, transfer: id, transferProfile: 'work-1',
    })
  })

  it('compares only real known browser facts without guessing country from timezone', () => {
    const matched = compareTransferToProfile(SAMPLE_HINTS, snapshot())
    assert.deepEqual(matched.map(r => r.id), ['os', 'screen', 'language', 'timezone'])
    assert.equal(matched.every(r => r.status === 'match'), true)
    assert.equal(matched.find(r => r.id === 'os')?.sourceMono, false)
    assert.equal(matched.find(r => r.id === 'os')?.targetMono, false)
    assert.equal(matched.find(r => r.id === 'screen')?.sourceMono, true)
    assert.equal(matched.find(r => r.id === 'language')?.sourceMono, true)
    assert.equal(matched.find(r => r.id === 'timezone')?.sourceMono, true)

    const mismatch = compareTransferToProfile(
      { ...SAMPLE_HINTS, timezone: 'Asia/Bangkok', inferredCountry: 'TH', screen: null },
      snapshot({ exitKind: 'system', exitCountry: null, state: 'stopped', os: 'linux', timezone: 'Asia/Singapore' }),
    )
    const byId = Object.fromEntries(mismatch.map(r => [r.id, r]))
    assert.equal(byId.os.status, 'differs')
    assert.equal(byId.screen.status, 'unknown')
    assert.equal(byId.screen.sourceMono, false)
    assert.equal(byId.timezone.status, 'differs')
    assert.equal(mismatch.some(r => r.source.includes('Thailand') || r.target.includes('Thailand')), false)

    const blankHints = compareTransferToProfile(
      { ...SAMPLE_HINTS, os: '   ', language: '   ', timezone: ' \t ' },
      snapshot(),
    )
    const blankById = Object.fromEntries(blankHints.map(r => [r.id, r]))
    assert.equal(blankById.os.source, 'Unknown')
    assert.equal(blankById.os.status, 'unknown')
    assert.equal(blankById.language.source, 'Unknown')
    assert.equal(blankById.language.status, 'unknown')
    assert.equal(blankById.language.sourceMono, false)
    assert.equal(blankById.timezone.source, 'Unknown')
    assert.equal(blankById.timezone.status, 'unknown')
    assert.equal(blankById.timezone.sourceMono, false)

    assert.equal(formatExitSummary(snapshot({ exitKind: 'system', exitCountry: null, exitLabel: null })), 'This computer')
    assert.equal(formatExitSummary(snapshot({ exitKind: 'none', exitCountry: null, exitLabel: null })), 'Offline')
    assert.match(formatExitSummary(snapshot({ exitKind: 'socks5', exitCountry: 'DE' })), /^SOCKS5 · /)
    assert.equal(formatExitSummary(snapshot({ exitKind: 'socks5', exitCountry: null, exitLabel: 'sg.example:1080' })), 'SOCKS5 · sg.example:1080')
  })

  it('ranks matching-country saved proxies first and picks preferred profile cleanly', () => {
    const makeProxy = (id: string, country: string | null, ok: boolean): SavedProxyView => ({
      id, name: id, kind: 'socks5', endpoint: `${id}:1080`, hasPassword: false, names: 'proxy',
      profileCount: 0, lastCheck: country ? { ok, rttMs: 42, ip: '1.2.3.4', country, checkedAt: 1 } : undefined,
    })
    const ranked = rankProxiesForCountry([
      makeProxy('us', 'US', true),
      makeProxy('de', 'DE', true),
      makeProxy('nl', 'NL', true),
    ], 'DE')
    assert.equal(ranked[0].id, 'de')

    const list = [
      snapshot({ id: 'stopped', state: 'stopped' }),
      snapshot({ id: 'ready', state: 'running' }),
    ]
    assert.equal(pickInitialProfileId(list, 'stopped', 'ready'), 'stopped')
    assert.equal(pickInitialProfileId(list, null, 'ready'), 'ready')
    assert.equal(pickInitialProfileId(list, null, null), 'ready')

    assert.equal(isHelperConnected({
      cliReady: true, wrapperInstalled: false, extensionAvailable: true, extensionDisplayPath: null,
      browsers: [], defaultFirefoxId: 'transfer@anclav.dev',
      allowedIds: [],
    }), false)
  })

  it('renders TransferAccountDialog with extension setup actions', async () => {
    const profile: ProfileDetail = {
      id: 'client-a',
      name: 'Client A',
      state: 'stopped',
      exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0,
      browserCap: 'ready',
      personaEnabled: true,
      exitView: { kind: 'none', hasPassword: false },
      exitPin: { mode: 'off' },
      components: ['browser'],
      sshAlias: 'anclav-client-a',
      sshConfigEnabled: false,
      location: 'local',
      encrypted: false,
      hostBuildEnabled: false,
      stale: false,
      exitChanged: false,
      outdated: false,
      resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
      device: {
        hostname: 'vm-1', user: 'admin', cpu: 'neoverse-n1', timezone: 'UTC',
        locale: 'en_US.UTF-8', mac: '52:54:00:00:00:01', machineId: 'a'.repeat(32), diskSerial: 'b'.repeat(20),
      },
      privacy: { presets: [], blocked: [], seen: [] },
      sizes: {
        maxCores: 8, minMemoryMib: 512, maxMemoryMib: 8192, comfortableMemoryMib: 4096,
        minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
      },
      ports: [],
    }
    renderUi(h(TransferAccountDialog, {
      open: true,
      profile,
      onOpenChange: () => {},
      onReviewTransfer: () => {},
      onOpenExtensionSettings: () => {},
    }))
    assert.ok(await screen.findByText('Transfer account'))
    assert.ok(await screen.findByText('Reveal extension folder'))
  })

  it('shows an error alert with Retry when nativeHostStatus fails in TransferAccountDialog', async () => {
    const original = api.nativeHostStatus
    let calls = 0
    api.nativeHostStatus = () => {
      calls += 1
      return calls === 1 ? Promise.reject(new Error('helper check failed')) : original()
    }
    try {
      const profile: ProfileDetail = {
        id: 'client-a', name: 'Client A', state: 'stopped', exit: 'none',
        hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready',
        personaEnabled: true, exitView: { kind: 'none', hasPassword: false }, exitPin: { mode: 'off' },
        components: ['browser'], sshAlias: 'anclav-client-a', sshConfigEnabled: false, location: 'local',
        encrypted: false, hostBuildEnabled: false, stale: false, exitChanged: false, outdated: false,
        resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
        device: {
          hostname: 'vm-1', user: 'admin', cpu: 'neoverse-n1', timezone: 'UTC',
          locale: 'en_US.UTF-8', mac: '52:54:00:00:00:01', machineId: 'a'.repeat(32), diskSerial: 'b'.repeat(20),
        },
        privacy: { presets: [], blocked: [], seen: [] },
        sizes: {
          maxCores: 8, minMemoryMib: 512, maxMemoryMib: 8192, comfortableMemoryMib: 4096,
          minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
        },
        ports: [],
      }
      renderUi(h(TransferAccountDialog, {
        open: true, profile, onOpenChange: () => {}, onReviewTransfer: () => {}, onOpenExtensionSettings: () => {},
      }))
      const retryBtn = await screen.findByRole('button', { name: 'Retry' })
      fireEvent.click(retryBtn)
      assert.ok(await screen.findByText('Reveal extension folder'))
      assert.equal(calls, 2)
    } finally {
      api.nativeHostStatus = original
    }
  })

  it('surfaces startError immediately and prevents unmount navigation hijack in SessionTransferPage', async () => {
    const origGet = api.getPendingTransfer
    const origCreate = api.createProfileFromTransfer
    const origApply = api.applyPendingTransfer
    const id = '0123456789abcdef0123456789abcdef'
    api.getPendingTransfer = () => Promise.resolve({
      id,
      sourceUrl: 'https://claude.ai/chat',
      primaryDomain: 'claude.ai',
      createdAtUnix: Math.floor(Date.now() / 1000),
      expiresAtUnix: Math.floor(Date.now() / 1000) + 900,
      preferredProfileId: 'p1',
      totalCookies: 2,
      domains: [{ domain: 'claude.ai', cookieCount: 2, httpOnlyCount: 1, secureCount: 2, authCookieCount: 1 }],
      hints: SAMPLE_HINTS,
      profiles: [snapshot()],
    })
    api.createProfileFromTransfer = () => Promise.resolve({
      profileId: 'new-1', profileName: 'claude.ai', transferId: id, startError: 'VMM runner missing',
    })
    let resolveApply: (() => void) | null = null
    api.applyPendingTransfer = () => new Promise(resolve => {
      resolveApply = () => resolve({ importedCookies: 2, alignedFields: [], openedUrl: true, warnings: [] })
    })
    try {
      let opened = false
      const { unmount } = renderUi(h(SessionTransferPage, {
        transferId: id, onBack: () => {}, onOpenProfile: () => { opened = true },
      }))
      assert.ok(await screen.findByRole('button', { name: 'Discard draft' }))
      assert.equal(screen.queryByText('Browser module'), null)
      assert.equal(screen.queryByText('Exit / region'), null)
      const newTab = await screen.findByText('New matched profile')
      fireEvent.click(newTab)
      const createBtn = await screen.findByRole('button', { name: 'Create profile & import' })
      fireEvent.click(createBtn)
      assert.ok(await screen.findByText('VMM runner missing'))
      assert.ok(await screen.findByRole('button', { name: 'Retry import' }))

      // Start import then unmount before it resolves -> onOpenProfile must NOT fire.
      fireEvent.click(screen.getByRole('button', { name: 'Retry import' }))
      unmount()
      if (resolveApply) (resolveApply as () => void)()
      await new Promise(r => setTimeout(r, 20))
      assert.equal(opened, false)
    } finally {
      api.getPendingTransfer = origGet
      api.createProfileFromTransfer = origCreate
      api.applyPendingTransfer = origApply
    }
  })

  it('shows inline readiness alerts for noLayer and onServer profiles and disables import', async () => {
    const baseTransfer = {
      id: '0123456789abcdef0123456789abcdef',
      sourceUrl: 'https://claude.ai/chat',
      primaryDomain: 'claude.ai',
      createdAtUnix: Math.floor(Date.now() / 1000),
      expiresAtUnix: Math.floor(Date.now() / 1000) + 900,
      preferredProfileId: 'p-nolayer',
      totalCookies: 2,
      domains: [{ domain: 'claude.ai', cookieCount: 2, httpOnlyCount: 1, secureCount: 2, authCookieCount: 1 }],
      hints: SAMPLE_HINTS,
      profiles: [],
    }
    const noLayer = snapshot({ id: 'p-nolayer', browserCap: 'noLayer' })
    const onServer = snapshot({ id: 'p-server', browserCap: 'onServer' })

    const first = renderUi(h(TransferExistingPanel, {
      transfer: baseTransfer,
      profiles: [noLayer, onServer],
      selectedProfileId: noLayer.id,
      onSelectProfile: () => {},
      alignFingerprint: true,
      onAlignChange: () => {},
      selectedCookieCount: 2,
      importing: false,
      onImport: () => {},
      onOpenProfile: () => {},
    }))
    assert.ok(await screen.findByText('This profile does not include the Browser component. Install or update the Browser component first.'))
    assert.equal((screen.getByRole('button', { name: 'Import 2 cookies' }) as HTMLButtonElement).disabled, true)
    first.unmount()

    renderUi(h(TransferExistingPanel, {
      transfer: baseTransfer,
      profiles: [noLayer, onServer],
      selectedProfileId: onServer.id,
      onSelectProfile: () => {},
      alignFingerprint: true,
      onAlignChange: () => {},
      selectedCookieCount: 2,
      importing: false,
      onImport: () => {},
      onOpenProfile: () => {},
    }))
    assert.ok(await screen.findByText('Session transfer is available for local profiles on this computer.'))
    assert.equal((screen.getByRole('button', { name: 'Import 2 cookies' }) as HTMLButtonElement).disabled, true)
  })

  it('allows running direct_host / browser-capable remote profiles for Session Transfer', () => {
    const baseTransfer = {
      id: '0123456789abcdef0123456789abcdef',
      sourceUrl: 'https://claude.ai/chat',
      primaryDomain: 'claude.ai',
      createdAtUnix: Math.floor(Date.now() / 1000),
      expiresAtUnix: Math.floor(Date.now() / 1000) + 900,
      preferredProfileId: null,
      totalCookies: 2,
      domains: [{ domain: 'claude.ai', cookieCount: 2, httpOnlyCount: 1, secureCount: 2, authCookieCount: 1 }],
      hints: SAMPLE_HINTS,
      profiles: [],
    }
    const directReady = snapshot({
      id: 'vps-direct',
      name: 'Hetzner Direct VPS',
      location: 'server',
      hasBrowser: true,
      browserCap: 'ready',
      state: 'running',
    })
    const directStopped = snapshot({
      id: 'vps-direct-stopped',
      name: 'Hetzner Stopped',
      location: 'server',
      hasBrowser: true,
      browserCap: 'notInstalled',
      state: 'stopped',
    })
    const remoteNoBrowser = snapshot({
      id: 'remote-kvm',
      name: 'Remote KVM',
      location: 'server',
      hasBrowser: true,
      browserCap: 'onServer',
      state: 'stopped',
    })

    assert.equal(pickInitialProfileId([remoteNoBrowser, directReady], null, null), 'vps-direct')
    assert.equal(pickInitialProfileId([remoteNoBrowser, directStopped], null, null), 'vps-direct-stopped')

    renderUi(h(TransferExistingPanel, {
      transfer: baseTransfer,
      profiles: [remoteNoBrowser, directReady],
      selectedProfileId: directReady.id,
      onSelectProfile: () => {},
      alignFingerprint: true,
      onAlignChange: () => {},
      selectedCookieCount: 2,
      importing: false,
      onImport: () => {},
      onOpenProfile: () => {},
    }))
    assert.equal(screen.queryByText('Session transfer is available for local profiles on this computer.'), null)
    assert.equal((screen.getByRole('button', { name: 'Import 2 cookies' }) as HTMLButtonElement).disabled, false)
  })
})
