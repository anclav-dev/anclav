/* Pure comparison, formatting, proxy ranking, and extension-ID validation helpers
   for Session Transfer v2 (`SessionTransferPage` and `TransferAccountDialog`). */
import type {
  BrowserOs, NativeHostStatus, SavedProxyView, TransferHints, TransferProfileSnapshot,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { countryFlag, countryName } from '~/shared/profile-words'

export type CompareStatus = 'match' | 'differs' | 'unknown'

export type ComparisonRow = {
  id: 'os' | 'screen' | 'language' | 'timezone'
  label: string
  source: string
  target: string
  status: CompareStatus
  sourceMono: boolean
  targetMono: boolean
}

const CHROME_ID_PATTERN = /^[a-p]{32}$/

const OS_LABELS: Record<string, string> = {
  macos: 'macOS',
  windows: 'Windows',
  linux: 'Linux',
}

export function osLabel(raw: string | null | undefined): string {
  if (!raw) return t('Unknown')
  return OS_LABELS[raw.toLowerCase()] ?? raw
}

export function formatScreen(screen: [number, number] | null | undefined): string {
  if (!screen) return t('Unknown')
  return `${screen[0]} × ${screen[1]}`
}

export function formatCountry(code: string | null | undefined): string {
  if (!code) return t('Unknown')
  const flag = countryFlag(code)
  const name = countryName(code)
  return flag ? `${flag} ${name}` : name
}

export function formatExitSummary(profile: TransferProfileSnapshot): string {
  if (profile.exitKind === 'none') return t('Offline')
  if (profile.exitKind === 'system') return t('This computer')
  const proto = profile.exitKind === 'wireguard'
    ? 'WireGuard'
    : profile.exitKind === 'socks5'
      ? 'SOCKS5'
      : profile.exitKind === 'ssh'
        ? 'SSH'
        : profile.exitKind === 'tor'
          ? 'Tor'
          : 'HTTP'
  const detail = profile.exitCountry
    ? formatCountry(profile.exitCountry)
    : profile.exitLabel
  return detail ? `${proto} · ${detail}` : proto
}

function primaryLanguageBase(tag: string | null | undefined): string {
  if (!tag) return ''
  return tag.trim().replace('_', '-').toLowerCase().split('-')[0] ?? ''
}

export function compareTransferToProfile(
  hints: TransferHints,
  profile: TransferProfileSnapshot,
): ComparisonRow[] {
  const sourceOs = hints.os?.trim().toLowerCase() || null
  const sourceLanguage = hints.language?.trim() || null
  const sourceTimezone = hints.timezone?.trim() || null
  const osMatch: CompareStatus = !sourceOs ? 'unknown' : sourceOs === profile.os ? 'match' : 'differs'
  const screenMatch: CompareStatus = !hints.screen
    ? 'unknown'
    : hints.screen[0] === profile.screen[0] && hints.screen[1] === profile.screen[1]
      ? 'match'
      : 'differs'
  const langMatch: CompareStatus = !sourceLanguage
    ? 'unknown'
    : primaryLanguageBase(sourceLanguage) === primaryLanguageBase(profile.language)
      ? 'match'
      : 'differs'
  const tzMatch: CompareStatus = !sourceTimezone
    ? 'unknown'
    : sourceTimezone === profile.timezone.trim()
      ? 'match'
      : 'differs'

  return [
    {
      id: 'os',
      label: t('Operating system'),
      source: osLabel(sourceOs),
      target: osLabel(profile.os),
      status: osMatch,
      sourceMono: false,
      targetMono: false,
    },
    {
      id: 'screen',
      label: t('Screen'),
      source: formatScreen(hints.screen),
      target: formatScreen(profile.screen),
      status: screenMatch,
      sourceMono: Boolean(hints.screen),
      targetMono: true,
    },
    {
      id: 'language',
      label: t('Language'),
      source: sourceLanguage ?? t('Unknown'),
      target: profile.language,
      status: langMatch,
      sourceMono: Boolean(sourceLanguage),
      targetMono: true,
    },
    {
      id: 'timezone',
      label: t('Time zone'),
      source: sourceTimezone ?? t('Unknown'),
      target: profile.timezone,
      status: tzMatch,
      sourceMono: Boolean(sourceTimezone),
      targetMono: true,
    },
  ]
}

export function rankProxiesForCountry(
  proxies: SavedProxyView[],
  country: string | null | undefined,
): SavedProxyView[] {
  const wanted = country?.toUpperCase() ?? null
  return [...proxies].sort((a, b) => {
    const aMatch = wanted !== null && a.lastCheck?.country?.toUpperCase() === wanted ? 1 : 0
    const bMatch = wanted !== null && b.lastCheck?.country?.toUpperCase() === wanted ? 1 : 0
    if (aMatch !== bMatch) return bMatch - aMatch
    const aOk = a.lastCheck?.ok ? 1 : 0
    const bOk = b.lastCheck?.ok ? 1 : 0
    if (aOk !== bOk) return bOk - aOk
    return (a.name ?? a.endpoint).localeCompare(b.name ?? b.endpoint)
  })
}

export function formatExpiryRemaining(expiresAtUnix: number, nowUnix: number): string {
  const secs = Math.max(0, expiresAtUnix - nowUnix)
  const mins = Math.ceil(secs / 60)
  if (mins <= 0) return t('Expired')
  return tn(mins, { one: 'Expires in {n} min', other: 'Expires in {n} min' })
}

export function isValidChromeId(raw: string): boolean {
  const trimmed = raw.trim()
  return trimmed.length === 0 || CHROME_ID_PATTERN.test(trimmed)
}

export function normalizeChromeId(raw: string): string | null {
  const trimmed = raw.trim()
  return trimmed.length > 0 ? trimmed : null
}

export function initialChromeId(status: NativeHostStatus): string {
  const match = status.browsers.find(b => b.kind === 'chrome' && b.installed && b.allowedId)
  return match?.allowedId ?? ''
}

export function isHelperConnected(status: NativeHostStatus): boolean {
  return status.wrapperInstalled && status.browsers.some(b => b.installed && b.validWrapper)
}

export function pickInitialProfileId(
  profiles: TransferProfileSnapshot[],
  routeProfileId: string | null,
  preferredId: string | null,
): string | null {
  if (routeProfileId && profiles.some(p => p.id === routeProfileId)) return routeProfileId
  if (preferredId && profiles.some(p => p.id === preferredId)) return preferredId
  const ready = profiles.find(p => p.hasBrowser && p.browserCap === 'ready' && p.state === 'running')
  if (ready) return ready.id
  const withBrowser = profiles.find(p => p.hasBrowser && p.browserCap !== 'onServer')
  if (withBrowser) return withBrowser.id
  return profiles[0]?.id ?? null
}

export function matchedOsLabel(os: string | null): BrowserOs {
  const lower = os?.toLowerCase()
  if (lower === 'macos') return 'macos'
  if (lower === 'windows') return 'windows'
  return 'linux'
}
