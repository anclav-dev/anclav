/* When the start screen (`StartScreen`) is worth drawing: a start quicker
   than a moment shows none, so it never flashes. */

/** A start quicker than this shows no start screen. */
const START_SCREEN_AFTER_MS = 150

/** How long from now until a start still going on earns the screen,
 *  counted from the window's opening. */
export function msUntilStartScreen(): number {
  return Math.max(0, START_SCREEN_AFTER_MS - performance.now())
}
