/* One-time post-upgrade «What's new» release highlights state.
   - Stored in `localStorage` (`STORAGE_KEYS.seenReleaseHighlights`) per release
     version so upgrading users see the summary once without blocking first-run
     onboarding (which marks the current version seen automatically).
   - Browser-preview helpers (`?whatsnew=1`, `?preloader=1`) are strictly
     disabled inside Tauri. */
import { STORAGE_KEYS, readStored, removeStored, writeStored } from '~/shared/storage'

export const RELEASE_HIGHLIGHTS_VERSION = '0.4.0'

let seenInRun = false

export function isReleaseHighlightsSeen(): boolean {
  return seenInRun || readStored(STORAGE_KEYS.seenReleaseHighlights) === RELEASE_HIGHLIGHTS_VERSION
}

export function markReleaseHighlightsSeen(): void {
  seenInRun = true
  writeStored(STORAGE_KEYS.seenReleaseHighlights, RELEASE_HIGHLIGHTS_VERSION)
}

/** Browser-preview-only helper (`?whatsnew=1`, never active in Tauri). */
export function isPreviewHighlightsForced(): boolean {
  if (typeof window === 'undefined' || '__TAURI_INTERNALS__' in window) return false
  return new URLSearchParams(window.location.search).get('whatsnew') === '1'
}

/** Browser-preview-only helper (`?preloader=1`, never active in Tauri). */
export function isPreviewPreloaderForced(): boolean {
  if (typeof window === 'undefined' || '__TAURI_INTERNALS__' in window) return false
  return new URLSearchParams(window.location.search).get('preloader') === '1'
}

export function resetReleaseHighlightsForTests(): void {
  seenInRun = false
  removeStored(STORAGE_KEYS.seenReleaseHighlights)
}
