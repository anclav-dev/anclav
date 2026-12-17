/* Pure helpers for Settings → Browser extension: each browser's state (from
   the helper's registration and the version its extension last talked in),
   which browsers to show, Chrome extension ID validation and prefill. */
import type { BrowserHostStatus, NativeHostStatus } from '~/shared/api'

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

/** Short display name of a browser. */
export function shortBrowserLabel(browser: BrowserHostStatus): string {
  return browser.id === 'chrome' ? 'Chrome' : browser.label
}

/**
 * One browser's state:
 * - `notAdded` — its extension never talked to anclav;
 * - `repair` — it did, but the browser can no longer reach anclav (the helper
 *   was removed or its registration is stale);
 * - `silent` — the browser runs but its extension has not talked when due
 *   (at the browser's start, hourly since): it was removed;
 * - `unused` — it has not talked for a day, the browser not seen running: most
 *   likely not opened since (nothing is wrong);
 * - `elsewhere` — it was loaded from another folder than the one anclav keeps
 *   up to date (an older app's place), so it cannot update itself;
 * - `updating` — it runs an older version and moves to the app's by itself;
 * - `working` — all is well.
 */
export type ExtensionState = 'notAdded' | 'repair' | 'silent' | 'unused' | 'elsewhere' | 'updating' | 'working'

/** A version anclav gave its copy of the extension: the shipped three numbers and one drawn from its files. */
export function isAppCopyVersion(version: string): boolean {
  return /^\d+\.\d+\.\d+\.\d+$/.test(version)
}

export function extensionState(browser: BrowserHostStatus, status: NativeHostStatus): ExtensionState {
  const seen = browser.seen?.version ?? null
  const current = status.extensionVersion ?? null
  if (seen === null) return 'notAdded'
  if (!status.wrapperInstalled || !browser.installed || !browser.validWrapper) return 'repair'
  if (browser.seen?.silent === true) return 'silent'
  if (browser.seen?.lately !== true) return 'unused'
  if (!isAppCopyVersion(seen)) return 'elsewhere'
  if (current !== null && seen !== current) return 'updating'
  return 'working'
}

/** The browsers to show: the ones installed here, and any its extension talked
 *  from lately (installed somewhere anclav does not look). One only heard from
 *  long ago and not found here is gone. */
export function shownBrowsers(status: NativeHostStatus): BrowserHostStatus[] {
  return status.browsers.filter(b => b.present || b.seen?.lately === true)
}

/** What the person pastes into the browser's picker: the folder (Chromium) or Firefox's manifest. */
export function pathToLoad(browser: BrowserHostStatus, status: NativeHostStatus): string | null {
  return browser.kind === 'firefox' ? status.firefoxManifestPath : status.extensionPath
}
