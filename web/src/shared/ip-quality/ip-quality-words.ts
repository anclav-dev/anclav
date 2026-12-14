/* Human words, semantic tones, and strict IP validation for the IP quality modal. */
import type {
  IpQualityFlags, IpQualityNetworkType, IpQualityProviderId, IpQualityProviderStatus,
  IpQualityVerdict,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

export function verdictLabel(verdict: IpQualityVerdict): string {
  switch (verdict) {
    case 'cleanIsp': return t('Clean ISP')
    case 'datacenter': return t('Datacenter · may trigger checks')
    case 'highRisk': return t('High risk · Flagged')
  }
}

export function verdictTone(verdict: IpQualityVerdict): DotTone {
  switch (verdict) {
    case 'cleanIsp': return 'ok'
    case 'datacenter': return 'attention'
    case 'highRisk': return 'broken'
  }
}

export function networkTypeLabel(kind: IpQualityNetworkType): string {
  switch (kind) {
    case 'isp': return t('ISP')
    case 'datacenter': return t('Datacenter')
    case 'mobile': return t('Mobile')
    case 'tor': return t('Tor')
    case 'unknown': return t('Unknown')
  }
}

export function providerDisplayName(provider: IpQualityProviderId): string {
  switch (provider) {
    case 'ipapiIs': return 'ipapi.is'
    case 'proxycheck': return 'proxycheck.io'
    case 'ipinfo': return 'ipinfo.io'
    case 'ipwhoIs': return 'ipwho.is'
    case 'ipqs': return 'IPQualityScore'
    case 'ipdata': return 'ipdata.co'
    case 'abuseipdb': return 'AbuseIPDB'
  }
}

export function providerStatusLabel(status: IpQualityProviderStatus): string {
  switch (status) {
    case 'ok': return t('OK')
    case 'rateLimited': return t('Rate limited')
    case 'timedOut': return t('Timed out')
    case 'invalidKey': return t('Invalid key')
    case 'error': return t('Unavailable')
  }
}

export function providerStatusTone(status: IpQualityProviderStatus): DotTone {
  switch (status) {
    case 'ok': return 'ok'
    case 'rateLimited':
    case 'timedOut': return 'attention'
    case 'invalidKey':
    case 'error': return 'broken'
  }
}

export function activeFlagLabels(flags: IpQualityFlags): string[] {
  const out: string[] = []
  if (flags.datacenter) out.push(t('Datacenter'))
  if (flags.vpn) out.push(t('VPN'))
  if (flags.proxy) out.push(t('Proxy'))
  if (flags.tor) out.push(t('Tor'))
  if (flags.abuser) out.push(t('Abuser'))
  if (flags.mobile) out.push(t('Mobile'))
  return out
}

const IPV4_RE = /^(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)$/
const IPV6_RE = /^[0-9a-fA-F:]{2,45}$/

/** Strict IP literal check before embedding an IP into external lookup URLs. */
export function isValidIpLiteral(raw: string): boolean {
  const s = raw.trim()
  if (IPV4_RE.test(s)) return true
  return s.includes(':') && IPV6_RE.test(s)
}

export function scamalyticsLookupUrl(ip: string): string | null {
  return isValidIpLiteral(ip) ? `https://scamalytics.com/ip/${encodeURIComponent(ip.trim())}` : null
}

export function ipqsLookupUrl(ip: string): string | null {
  return isValidIpLiteral(ip)
    ? `https://www.ipqualityscore.com/free-ip-lookup-proxy-vpn-test/lookup/${encodeURIComponent(ip.trim())}`
    : null
}
