/* On-demand IP quality modal: opt-in consent gate, verdict & geo-mismatch display,
   graceful provider degradation, encrypted BYOK keys fold, and isolated browser links. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type IpQualityFlags, type IpQualityReport } from '../src/shared/api.ts'
import { onProfileBrowserPage } from '../src/shared/browser-pages.ts'
import { IpQualityModal } from '../src/shared/ip-quality/IpQualityModal.tsx'
import { ipqsLookupUrl, isValidIpLiteral, scamalyticsLookupUrl } from '../src/shared/ip-quality/ip-quality-words.ts'
import { STORAGE_KEYS } from '../src/shared/storage.ts'

const NO_FLAGS: IpQualityFlags = {
  datacenter: false, vpn: false, proxy: false, tor: false, abuser: false, mobile: false,
}

const CLEAN_REPORT: IpQualityReport = {
  ip: '198.51.100.42',
  verdict: 'cleanIsp',
  networkType: 'isp',
  riskScore: 6,
  country: 'NL',
  timezone: 'Europe/Amsterdam',
  asn: 'AS1136',
  org: 'KPN B.V.',
  flags: NO_FLAGS,
  consistency: {
    countries: ['NL'],
    timezones: ['Europe/Amsterdam'],
    countryMismatch: false,
    timezoneMismatch: false,
  },
  providers: [
    { provider: 'ipapiIs', status: 'ok', ip: '198.51.100.42', country: 'NL', timezone: 'Europe/Amsterdam', flags: NO_FLAGS },
    { provider: 'proxycheck', status: 'ok', ip: '198.51.100.42', country: 'NL', riskScore: 6, flags: NO_FLAGS },
  ],
}

const DATACENTER_MISMATCH: IpQualityReport = {
  ip: '203.0.113.77',
  verdict: 'datacenter',
  networkType: 'datacenter',
  riskScore: 54,
  country: 'DE',
  timezone: 'Europe/Berlin',
  asn: 'AS24940',
  org: 'Hetzner Online GmbH',
  flags: { ...NO_FLAGS, datacenter: true, proxy: true },
  consistency: {
    countries: ['DE', 'US'],
    timezones: ['Europe/Berlin', 'America/New_York'],
    countryMismatch: true,
    timezoneMismatch: true,
  },
  providers: [
    { provider: 'ipapiIs', status: 'ok', country: 'DE', timezone: 'Europe/Berlin', flags: { ...NO_FLAGS, datacenter: true } },
    { provider: 'ipwhoIs', status: 'rateLimited', flags: NO_FLAGS, error: 'HTTP 429' },
  ],
}

const orig = {
  checkProfileIpQuality: api.checkProfileIpQuality,
  checkSavedProxyIpQuality: api.checkSavedProxyIpQuality,
  ipQualityKeysStatus: api.ipQualityKeysStatus,
  setIpQualityKey: api.setIpQualityKey,
  browserShow: api.browserShow,
}

beforeEach(() => {
  window.localStorage.removeItem(STORAGE_KEYS.ipQualityConsent.name)
  api.ipQualityKeysStatus = async () => ({ ipqs: false, ipdata: false, abuseipdb: false })
  api.setIpQualityKey = async () => ({ ipqs: false, ipdata: false, abuseipdb: false })
  api.checkProfileIpQuality = async () => CLEAN_REPORT
  api.checkSavedProxyIpQuality = async () => CLEAN_REPORT
  api.browserShow = async () => {}
})

afterEach(() => {
  window.localStorage.removeItem(STORAGE_KEYS.ipQualityConsent.name)
  Object.assign(api, orig)
})

describe('IP quality modal & helpers', () => {
  it('validates IP literals strictly before building Scamalytics/IPQS URLs', () => {
    assert.equal(isValidIpLiteral('198.51.100.42'), true)
    assert.equal(isValidIpLiteral('2001:db8::1'), true)
    assert.equal(isValidIpLiteral('198.51.100.42/../../evil'), false)
    assert.equal(isValidIpLiteral('not-an-ip'), false)
    assert.equal(scamalyticsLookupUrl('198.51.100.42'), 'https://scamalytics.com/ip/198.51.100.42')
    assert.equal(ipqsLookupUrl('evil.example?x=1'), null)
  })

  it('requires explicit consent before making any request and persists Don\'t ask again', async () => {
    let checks = 0
    api.checkProfileIpQuality = async () => { checks += 1; return CLEAN_REPORT }

    const { unmount } = renderUi(h(IpQualityModal, {
      open: true,
      target: { kind: 'profile', profileId: 'p1', label: 'Work', exitKind: 'socks5', browserReady: false },
      onClose: () => {},
    }))

    assert.equal(checks, 0, 'must not call reputation APIs before user confirms')
    assert.ok(screen.getByText(/strictly through the selected exit/))

    await userClick(screen.getByText("Don't ask again"))
    await userClick(screen.getByRole('button', { name: 'Run check' }))

    await waitFor(() => assert.ok(screen.getByText('Clean ISP')))
    assert.equal(checks, 1)
    assert.equal(window.localStorage.getItem(STORAGE_KEYS.ipQualityConsent.name), '1')
    assert.equal(screen.queryByRole('button', { name: /Scamalytics/ }), null, 'browser links hidden when browser not ready')
    unmount()
  })

  it('renders datacenter geo mismatch warning, degraded provider status, and isolated browser links', async () => {
    window.localStorage.setItem(STORAGE_KEYS.ipQualityConsent.name, '1')
    api.checkProfileIpQuality = async () => DATACENTER_MISMATCH
    const opened: [string, string | undefined][] = []
    const stop = onProfileBrowserPage((id, url) => { opened.push([id, url]) })

    renderUi(h(IpQualityModal, {
      open: true,
      target: { kind: 'profile', profileId: 'p2', label: 'Research', exitKind: 'socks5', browserReady: true },
      onClose: () => {},
    }))

    await waitFor(() => assert.ok(screen.getByText('Datacenter · may trigger checks')))
    assert.ok(screen.getByText('Database geo mismatch (possible broadcast IP)'))
    assert.ok(screen.getByText(/DE \/ US/))

    await userClick(screen.getByRole('button', { name: /Provider breakdown/ }))
    await waitFor(() => assert.ok(screen.getByText('Rate limited')))

    await userClick(screen.getByRole('button', { name: /Scamalytics/ }))
    stop()
    assert.deepEqual(opened, [['p2', 'https://scamalytics.com/ip/203.0.113.77']])
  })

  it('saves and clears optional BYOK API keys through the encrypted vault API', async () => {
    const calls: [string, string | null][] = []
    api.setIpQualityKey = async (provider, key) => {
      calls.push([provider, key])
      return { ipqs: Boolean(key), ipdata: false, abuseipdb: false }
    }

    renderUi(h(IpQualityModal, {
      open: true,
      target: { kind: 'savedProxy', proxyId: 'px-1', label: 'NL Socks' },
      onClose: () => {},
    }))

    await userClick(screen.getByRole('button', { name: /Optional API keys/ }))
    const input = await waitFor(() => screen.getByLabelText('IPQualityScore'))
    await act(async () => { fireEvent.change(input, { target: { value: 'secret-ipqs-token' } }) })
    const saveButtons = screen.getAllByRole('button', { name: 'Save' })
    await userClick(saveButtons[0])

    await waitFor(() => assert.ok(screen.getByText('Saved in vault')))
    assert.deepEqual(calls, [['ipqs', 'secret-ipqs-token']])

    await userClick(screen.getByRole('button', { name: 'Clear' }))
    await waitFor(() => assert.equal(screen.queryByText('Saved in vault'), null))
    assert.deepEqual(calls, [['ipqs', 'secret-ipqs-token'], ['ipqs', null]])
  })
})
