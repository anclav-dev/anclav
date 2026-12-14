/* What the rest of the page asks about the profiles' terminals, kept apart
   from xterm so asking does not load it. `sessions` keeps it current.

   A profile has a first terminal (slot 1: the one its own window shows, text
   typed for it goes to, a sign-in runs in) and may have more beside it, each in
   a pane of its own. A terminal is named as the core names it: the profile's
   id for its first, `<id>#<slot>` for the others (a profile's id has no `#`). */

/** A terminal's name, as the core names its shell. */
export function terminalKey(profileId: string, slot = 1): string {
  return slot > 1 ? `${profileId}#${slot}` : profileId
}

function profileOfKey(key: string): string {
  return key.split('#', 1)[0]
}

/** Terminals whose shell runs (opening, live, or in its own window), not ended. */
export const runningShells = new Set<string>()

/** Whether any shell of the profile runs (stopping the machine ends them). */
export function anyShellRuns(profileId: string): boolean {
  for (const key of runningShells) if (profileOfKey(key) === profileId) return true
  return false
}

/** Profiles whose first shell is shown in its own window. */
export const inWindow = new Set<string>()

/** Typing into a profile's first shell, live and shown in this page: in order
 *  with the keys typed into it. */
export const typists = new Map<string, (text: string) => void>()

/** Asks the app to show a profile's first terminal in its pane (set by the
 *  app's shell). */
let showTab: ((profileId: string) => void) | null = null

export function onShowTerminalTab(show: (profileId: string) => void): () => void {
  showTab = show
  return () => { if (showTab === show) showTab = null }
}

export function showTerminalTab(profileId: string) {
  showTab?.(profileId)
}

/** Ends a terminal's shell and forgets its screen: set once the sessions load
 *  (a terminal never shown has nothing to end). */
let ender: ((profileId: string, slot: number) => void) | null = null

export function setTerminalEnder(end: (profileId: string, slot: number) => void) {
  ender = end
}

export function endTerminal(profileId: string, slot: number) {
  ender?.(profileId, slot)
}
