/* Timing constants and dwell-clock state for the startup preloader
   (`StartScreen` / `StartGate`): shown immediately with a soft entrance, held
   long enough to never flash on fast launches, status text changes debounced
   across handoffs so rapid stages never strobe, then faded out smoothly over
   the ready app shell. */

/** Minimum visible dwell time so ultra-fast launches never jitter or blink. */
export const START_SCREEN_MIN_MS = 560

/** Fade-out duration before unmounting the overlay. */
export const START_SCREEN_EXIT_MS = 260

/** Minimum hold per status line so rapid startup stages never strobe the footer. */
export const START_STATUS_HOLD_MS = 320

let firstShownAt: number | null = null
let lastStatusText: string | undefined
let lastStatusShownAt = 0

/** Always 0: the preloader shows immediately on window open so fast starts never flash. */
export function msUntilStartScreen(): number {
  return 0
}

export function wasStartScreenShown(): boolean {
  return firstShownAt !== null
}

export function markStartScreenShown(): void {
  if (firstShownAt === null) firstShownAt = performance.now()
}

export function getLastStartStatus(): { text: string | undefined; shownAt: number } {
  return { text: lastStatusText, shownAt: lastStatusShownAt }
}

export function recordStartStatus(text: string): void {
  lastStatusText = text
  lastStatusShownAt = performance.now()
}

export function msUntilStartScreenCanExit(minShowMs = START_SCREEN_MIN_MS): number {
  if (firstShownAt === null) return 0
  return Math.max(0, minShowMs - (performance.now() - firstShownAt))
}

export function resetStartScreenClockForTest(): void {
  firstShownAt = null
  lastStatusText = undefined
  lastStatusShownAt = 0
}
