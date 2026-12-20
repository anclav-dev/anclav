/* Session dismissal and first-run onboarding state for `ImageGate`:
   - `imageGateDismissed` (`sessionStorage`) prevents `NoImageScreen` from
     reopening after «Later» across a language-switch reload.
   - `onboardingDone` (`localStorage`) records completed or skipped first-run
     onboarding so it never reappears on subsequent launches.
   - `onboardingDraft` (`sessionStorage`) keeps the active `{ step, mode }`
     across a language-switch reload during onboarding. */
import { STORAGE_KEYS, readStored, removeStored, writeStored, writeStoredJson } from '~/shared/storage'

import { markReleaseHighlightsSeen } from './release-highlights-model'

export type OnboardingStep = 1 | 2 | 3
export type OnboardingMode = 'local' | 'server'
export type OnboardingDraft = {
  step: OnboardingStep
  mode: OnboardingMode
}

let dismissedInRun = false
let onboardingDoneInRun = false

export function isImageGateDismissed(): boolean {
  return dismissedInRun || readStored(STORAGE_KEYS.imageGateDismissed) === '1'
}

export function markImageGateDismissed(): void {
  dismissedInRun = true
  writeStored(STORAGE_KEYS.imageGateDismissed, '1')
}

export function isOnboardingDone(): boolean {
  return onboardingDoneInRun || readStored(STORAGE_KEYS.onboardingDone) === '1'
}

export function markOnboardingDone(): void {
  onboardingDoneInRun = true
  writeStored(STORAGE_KEYS.onboardingDone, '1')
  markReleaseHighlightsSeen()
}

export function readOnboardingDraft(): OnboardingDraft | null {
  const raw = readStored(STORAGE_KEYS.onboardingDraft)
  if (!raw) return null
  try {
    const parsed = JSON.parse(raw) as unknown
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null
    const obj = parsed as Record<string, unknown>
    const step = obj.step
    const mode = obj.mode
    if ((step === 1 || step === 2 || step === 3) && (mode === 'local' || mode === 'server')) {
      return { step, mode }
    }
    return null
  } catch {
    return null
  }
}

export function writeOnboardingDraft(draft: OnboardingDraft): void {
  writeStoredJson(STORAGE_KEYS.onboardingDraft, draft)
}

export function clearOnboardingDraft(): void {
  removeStored(STORAGE_KEYS.onboardingDraft)
}

/** Browser-preview-only visual inspection helper (`?onboarding=1`, never active in Tauri). */
export function isPreviewOnboardingForced(): boolean {
  if (typeof window === 'undefined' || '__TAURI_INTERNALS__' in window) return false
  return new URLSearchParams(window.location.search).get('onboarding') === '1'
}

/** For tests: simulate a full page reload (clears memory, keeps storage). */
export function resetImageGateMemoryForTests(): void {
  dismissedInRun = false
  onboardingDoneInRun = false
}

/** For tests: clear both memory and storage between test cases. */
export function resetImageGateForTests(): void {
  dismissedInRun = false
  onboardingDoneInRun = false
  removeStored(STORAGE_KEYS.imageGateDismissed)
  removeStored(STORAGE_KEYS.onboardingDone)
  removeStored(STORAGE_KEYS.onboardingDraft)
}
