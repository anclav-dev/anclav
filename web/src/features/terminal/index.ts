/* A profile's terminals: their panes in the right panel, the first one's own
   window, and what the rest of the app asks of them. The pane and the window
   (and xterm with them) load only when a terminal is first shown; the rest
   asks `registry` and loads nothing. */
import { lazy } from 'react'

import { api } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

import { anyShellRuns, endTerminal, inWindow, runningShells, showTerminalTab, terminalKey, typists } from './registry'
import { terminalSettings } from './settings'

export const TerminalPane = lazy(() => import('./TerminalPane').then(m => ({ default: m.TerminalPane })))
export const TerminalWindow = lazy(() => import('./TerminalWindow').then(m => ({ default: m.TerminalWindow })))
export { onShowTerminalTab } from './registry'
export { isMonospaced } from './fonts'
export { keepGreeting } from './greeting-facts'
export { DEFAULT_TERMINAL_SETTINGS } from './settings'
export { TerminalPreview } from './TerminalPreview'
export { THEME_IDS, THEME_LABELS, themeSwatch } from './themes'

/** Whether any terminal of the profile has a shell that runs (stopping the
 *  machine ends them). */
export function shellRuns(profileId: string): boolean {
  return anyShellRuns(profileId)
}

/** Whether closing this terminal's pane would end a shell the person is asked
 *  about first (the setting is on and the shell runs). */
export function closingAsks(profileId: string, slot: number): boolean {
  return terminalSettings().confirmClose && runningShells.has(terminalKey(profileId, slot))
}

/** Ends the terminal's shell (its pane was closed). */
export function closeTerminal(profileId: string, slot: number) {
  endTerminal(profileId, slot)
}

/** Types `text` into the profile's first shell as if from the keyboard: into
 *  the one this page shows, the one in its own window, or the next to open. */
export function typeInTerminal(profileId: string, text: string) {
  const type = typists.get(profileId)
  if (type) type(text)
  else api.terminalType(profileId, text).catch(showError)
}

/** Shows the profile's first terminal where the person keeps it: its window
 *  when the shell is there, else its pane (whose shell opens here or in a
 *  window, as the settings say). */
export function showTerminal(profileId: string) {
  if (inWindow.has(profileId)) api.terminalWindowShow(profileId).catch(showError)
  else showTerminalTab(profileId)
}

/** Opens the profile's first terminal (embedded or in its window, as the
 *  settings say) and runs `command` in its shell: a sign-in, an install. */
export function runInTerminal(profileId: string, command: string) {
  typeInTerminal(profileId, `${command}\r`)
  showTerminal(profileId)
}
