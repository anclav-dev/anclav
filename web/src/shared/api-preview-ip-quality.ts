/* Preview-mode mock for on-demand exit & saved-proxy IP quality checks and
   optional BYOK API key status toggles (never makes real network calls). */
import type {
  ExitKind, IpQualityByokProvider, IpQualityFlags, IpQualityKeysStatus, IpQualityProviderObservation,
  IpQualityReport, ReachApi,
} from './api-types-network'
import { CoreError } from './core-errors'

const NO_FLAGS: IpQualityFlags = {
  datacenter: false,
  vpn: false,
  proxy: false,
  tor: false,
  abuser: false,
  mobile: false,
}

function cleanIspReport(keys: IpQualityKeysStatus): IpQualityReport {
  const providers: IpQualityProviderObservation[] = [
    {
      provider: 'ipapiIs',
      status: 'ok',
      ip: '198.51.100.42',
      country: 'NL',
      timezone: 'Europe/Amsterdam',
      asn: 'AS1136',
      org: 'KPN B.V.',
      networkType: 'isp',
      flags: NO_FLAGS,
    },
    {
      provider: 'proxycheck',
      status: 'ok',
      ip: '198.51.100.42',
      country: 'NL',
      timezone: 'Europe/Amsterdam',
      asn: 'AS1136',
      org: 'KPN B.V.',
      networkType: 'isp',
      riskScore: 8,
      flags: NO_FLAGS,
    },
    {
      provider: 'ipinfo',
      status: 'ok',
      ip: '198.51.100.42',
      country: 'NL',
      timezone: 'Europe/Amsterdam',
      asn: 'AS1136',
      org: 'KPN B.V.',
      flags: NO_FLAGS,
    },
    {
      provider: 'ipwhoIs',
      status: 'ok',
      ip: '198.51.100.42',
      country: 'NL',
      timezone: 'Europe/Amsterdam',
      asn: 'AS1136',
      org: 'KPN B.V.',
      flags: NO_FLAGS,
    },
  ]
  if (keys.ipqs) {
    providers.push({
      provider: 'ipqs', status: 'ok', ip: '198.51.100.42', country: 'NL', timezone: 'Europe/Amsterdam',
      riskScore: 4, flags: NO_FLAGS,
    })
  }
  if (keys.ipdata) {
    providers.push({
      provider: 'ipdata', status: 'ok', ip: '198.51.100.42', country: 'NL', timezone: 'Europe/Amsterdam',
      networkType: 'isp', flags: NO_FLAGS,
    })
  }
  if (keys.abuseipdb) {
    providers.push({
      provider: 'abuseipdb', status: 'ok', ip: '198.51.100.42', country: 'NL',
      riskScore: 0, flags: NO_FLAGS,
    })
  }
  return {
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
    providers,
  }
}

function datacenterMismatchReport(): IpQualityReport {
  const dcFlags: IpQualityFlags = { ...NO_FLAGS, datacenter: true, proxy: true }
  return {
    ip: '203.0.113.77',
    verdict: 'datacenter',
    networkType: 'datacenter',
    riskScore: 54,
    country: 'DE',
    timezone: 'Europe/Berlin',
    asn: 'AS24940',
    org: 'Hetzner Online GmbH',
    flags: dcFlags,
    consistency: {
      countries: ['DE', 'US'],
      timezones: ['Europe/Berlin', 'America/New_York'],
      countryMismatch: true,
      timezoneMismatch: true,
    },
    providers: [
      {
        provider: 'ipapiIs', status: 'ok', ip: '203.0.113.77', country: 'DE', timezone: 'Europe/Berlin',
        asn: 'AS24940', org: 'Hetzner Online GmbH', networkType: 'datacenter', flags: dcFlags,
      },
      {
        provider: 'proxycheck', status: 'ok', ip: '203.0.113.77', country: 'DE', timezone: 'Europe/Berlin',
        networkType: 'datacenter', riskScore: 66, flags: dcFlags,
      },
      {
        provider: 'ipinfo', status: 'ok', ip: '203.0.113.77', country: 'US', timezone: 'America/New_York',
        asn: 'AS24940', org: 'Hetzner Online GmbH', flags: NO_FLAGS,
      },
      {
        provider: 'ipwhoIs', status: 'rateLimited', flags: NO_FLAGS, error: 'HTTP 429',
      },
    ],
  }
}

export function previewIpQualityApi(
  later: <T>(value: T) => Promise<T>,
  exitKindOf: (id: string) => ExitKind,
): Pick<
  ReachApi,
  'checkProfileIpQuality' | 'checkSavedProxyIpQuality' | 'ipQualityKeysStatus' | 'setIpQualityKey'
> {
  const keys: IpQualityKeysStatus = { ipqs: false, ipdata: false, abuseipdb: false }

  return {
    checkProfileIpQuality(id) {
      if (exitKindOf(id) === 'none') {
        return Promise.reject(new CoreError({ kind: 'failed', code: 'noExit' }))
      }
      return later(id === 'work' ? datacenterMismatchReport() : cleanIspReport(keys))
    },
    checkSavedProxyIpQuality() {
      return later(cleanIspReport(keys))
    },
    ipQualityKeysStatus: () => later({ ...keys }),
    setIpQualityKey(provider: IpQualityByokProvider, key: string | null) {
      keys[provider] = Boolean(key && key.trim())
      return later({ ...keys })
    },
  }
}
