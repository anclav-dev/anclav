/* Pure helpers for cookie import/export domain selection, >500-domain
   include/exclude filtering, and OS display labels. */
import type { CookieDomainCount } from '~/shared/api'

export function selectedDomainList(domains: CookieDomainCount[], deselected: ReadonlySet<string>): string[] {
  return domains.filter(d => !deselected.has(d.domain)).map(d => d.domain)
}

export function selectedCookieCount(domains: CookieDomainCount[], deselected: ReadonlySet<string>): number {
  return domains.reduce((sum, d) => (deselected.has(d.domain) ? sum : sum + d.count), 0)
}

export function hasSelectedCookies(
  domains: CookieDomainCount[],
  deselected: ReadonlySet<string>,
  includeOmitted: boolean,
  omittedDomains: number,
): boolean {
  return selectedCookieCount(domains, deselected) > 0 || (includeOmitted && omittedDomains > 0)
}

/** Builds include/exclude IPC filters so unchecking a few domains from a
 *  >500-domain list never silently drops domains 501+. */
export function buildDomainFilters(
  domains: CookieDomainCount[],
  deselected: ReadonlySet<string>,
  includeOmitted: boolean,
  omittedDomains: number,
): { selectedDomains: string[] | null; excludedDomains: string[] | null } {
  if (includeOmitted) {
    if (deselected.size === 0) return { selectedDomains: null, excludedDomains: null }
    if (omittedDomains > 0) return { selectedDomains: null, excludedDomains: [...deselected] }
    return { selectedDomains: selectedDomainList(domains, deselected), excludedDomains: null }
  }
  return { selectedDomains: selectedDomainList(domains, deselected), excludedDomains: null }
}

export function osDisplayName(raw: string): string {
  switch (raw.toLowerCase()) {
    case 'macos': return 'macOS'
    case 'windows': return 'Windows'
    case 'linux': return 'Linux'
    default: return raw
  }
}
