/* Pure helpers for Settings → Browser extension (Chrome extension ID validation,
   initial ID prefill, and status dot mapping). */
import type { BrowserHostStatus, NativeHostStatus } from '~/shared/api'
import type { DotTone } from '~/shared/ui/dot'

/** Strictly 32 lowercase characters in a–p, matching Chromium's extension ID format. */
export const CHROME_ID_PATTERN = /^[a-p]{32}$/

/** Returns true when empty (Firefox-only install) or a valid 32-char a–p Chromium ID. */
export function isValidChromeExtensionId(raw: string): boolean {
  const trimmed = raw.trim()
  return trimmed.length === 0 || CHROME_ID_PATTERN.test(trimmed)
}

/** Normalizes the extension ID input: trimmed string, or null when blank. */
export function normalizeChromeExtensionId(raw: string): string | null {
  const trimmed = raw.trim()
  return trimmed.length > 0 ? trimmed : null
}

/** Picks an existing installed Chromium extension ID, falling back to the pinned default extension ID. */
export function initialChromeExtensionId(status: NativeHostStatus): string {
  const match = status.browsers.find(b => b.kind === 'chrome' && b.installed && b.allowedId)
  return match?.allowedId ?? status.defaultExtensionId ?? ''
}

/** Status dot colour for a browser Native Messaging host entry. */
export function browserDotTone(browser: BrowserHostStatus): DotTone {
  if (browser.installed && browser.validWrapper) return 'ok'
  if (browser.installed) return 'attention'
  return 'off'
}

/** Short display name for the compact browser status strip. */
export function shortBrowserLabel(browser: BrowserHostStatus): string {
  return browser.id === 'chrome' ? 'Chrome' : browser.label
}
