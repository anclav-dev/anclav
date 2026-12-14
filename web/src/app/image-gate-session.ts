/* Session dismissal state for `ImageGate`: persisted in `sessionStorage` so a
   language-switch reload never re-opens `NoImageScreen` after «Later», and in
   a module boolean as fallback if storage is unavailable. Resets cleanly on a
   fresh app launch. */
import { STORAGE_KEYS, readStored, removeStored, writeStored } from '~/shared/storage'

let dismissedInRun = false

export function isImageGateDismissed(): boolean {
  return dismissedInRun || readStored(STORAGE_KEYS.imageGateDismissed) === '1'
}

export function markImageGateDismissed(): void {
  dismissedInRun = true
  writeStored(STORAGE_KEYS.imageGateDismissed, '1')
}

/** For tests: simulate a full page reload (clears memory, keeps sessionStorage). */
export function resetImageGateMemoryForTests(): void {
  dismissedInRun = false
}

/** For tests: clear both memory and sessionStorage between test cases. */
export function resetImageGateForTests(): void {
  dismissedInRun = false
  removeStored(STORAGE_KEYS.imageGateDismissed)
}
