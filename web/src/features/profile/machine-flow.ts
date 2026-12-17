/* Start and stop as the header shows them. A click is answered at once (the
   button turns busy) and the core's own state takes over when it arrives: the
   click remembers the state it was made in, and stops counting once the
   machine has left it (or the core said it failed). A restart is one call that
   stops and starts: while it runs the machine reads «Restarting». Pure rules,
   no React. */
import type { ProfileState } from '~/shared/api'
import { t } from '~/shared/i18n'
import { stateWord, type StopMeta } from '~/shared/profile-words'

export type Pending = { action: 'start' | 'stop'; from: ProfileState } | null

export type MachineView = {
  /** The one action the header offers now. */
  action: 'start' | 'stop'
  /** Its button turns busy (a spinner) and takes no click. */
  busy: boolean
  /** A restart is under way: the machine stops and starts again. */
  restarting: boolean
  /** The state to show: the click's own while the core has not answered yet. */
  shown: ProfileState
  /** A shell needs a running machine: the terminal and the ssh command. */
  canConnect: boolean
  /** The browser starts a stopped machine first; one that stops waits. */
  canBrowse: boolean
}

/** The click still waits for the core: the machine is where it was clicked. */
export function waiting(state: ProfileState, pending: Pending): boolean {
  return pending !== null && pending.from === state
}

export function machineView(state: ProfileState, pending: Pending, restarting = false): MachineView {
  const shown: ProfileState = waiting(state, pending) ? (pending?.action === 'start' ? 'starting' : 'stopping') : state
  const action = shown === 'running' || shown === 'stopping' ? 'stop' : 'start'
  return {
    action,
    busy: restarting || shown === 'starting' || shown === 'stopping',
    restarting,
    shown,
    canConnect: shown === 'running',
    canBrowse: shown !== 'stopping',
  }
}

/** The state as the badge and the busy button say it. */
export function machineWord(view: MachineView, meta?: boolean | StopMeta): string {
  return view.restarting ? t('Restarting') : stateWord(view.shown, meta)
}

/** The click is spent once the machine left the state it was made in: a
 *  machine that went «starting» and back to «stopped» (a start that failed)
 *  must not look busy again. */
export function settle(state: ProfileState, pending: Pending): Pending {
  return waiting(state, pending) ? pending : null
}

/** The click to remember, or none when the action makes no sense now. */
export function press(state: ProfileState, pending: Pending): Pending {
  const view = machineView(state, pending)
  if (view.busy) return pending
  return { action: view.action, from: state }
}
