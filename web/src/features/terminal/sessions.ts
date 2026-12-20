/* The profiles' terminals in the main window (veil's `terminalSessions`, over
   the app's own pseudo-terminal): ssh into the machine, its screen kept in the
   page's memory, so a pane that is hidden, or shown again, keeps the same
   shell, which runs on meanwhile. The core keeps the shell and the recent past
   of its output, so a profile's first shell can move into a window of its own
   and back (`apps/desktop/src/terminal_screen.rs`): while it is there this
   page shows only that it is. A shell that ends keeps its last screen here
   until the person opens a new one. Each terminal is named by its profile and
   slot (`registry.terminalKey`). */
import { api, errorMessage, type TerminalEvent, type TerminalHandle } from '~/shared/api'
import { requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { profileSummary } from '~/shared/profiles-store'
import { showError } from '~/shared/ui/error-toast'

import { inWindow, runningShells, setTerminalEnder, terminalKey, typists } from './registry'
import { keepGreeting } from './greeting-facts'
import { loadTerminalSettings, terminalSettings } from './settings'
import { createView, endedLine, shellOutput, type TerminalView } from './view'

export type TerminalState = 'opening' | 'live' | 'away' | 'ended' | 'failed'

export type TerminalSession = {
  profileId: string
  /** Which of the profile's terminals: 1 is its first. */
  slot: number
  /** Made when the shell is first shown here. */
  view: TerminalView | null
  handle: TerminalHandle | null
  state: TerminalState
  error: string
  /** The terminal rang (a visual bell): the surface flashes. */
  bells: number
  /** Types into the shell, in order with the keys (once its screen exists). */
  type: ((text: string) => void) | null
  /** The shell's output onto the screen (once its screen exists). */
  output: ReturnType<typeof shellOutput> | null
}

/** The width a greeting is made for when the shell opens in a window (not made yet). */
const WINDOW_COLUMNS = 80

const live = new Map<string, TerminalSession>()

const keyOf = (s: TerminalSession) => terminalKey(s.profileId, s.slot)
const current = (s: TerminalSession) => live.get(keyOf(s)) === s

/** Any terminal changed: the version goes up and the pages that show one hear it. */
let version = 0
const watchers = new Set<() => void>()

function changed() {
  version += 1
  for (const fn of watchers) fn()
}

export function subscribeTerminals(fn: () => void): () => void {
  watchers.add(fn)
  return () => { watchers.delete(fn) }
}

export function terminalsVersion(): number {
  return version
}

function notify(s: TerminalSession) {
  if (current(s)) {
    const key = keyOf(s)
    if (s.state === 'ended' || s.state === 'failed') runningShells.delete(key)
    else runningShells.add(key)
    // Only a profile's first terminal has a window and takes typed text.
    if (s.slot === 1) {
      if (s.state === 'away') inWindow.add(s.profileId)
      else inWindow.delete(s.profileId)
      if (s.state === 'live' && s.type) typists.set(s.profileId, s.type)
      else typists.delete(s.profileId)
    }
  }
  changed()
}

/** The session's screen, made the first time it is needed. */
function viewOf(s: TerminalSession): TerminalView {
  if (s.view) return s.view
  // Keys go in order: the next write leaves when the one before arrived. Only
  // a shell that runs here, or opens, takes them: keys typed into an ended,
  // failed or moved-away screen are dropped, never replayed into a later shell.
  let queue = ''
  let sending = false
  const takesKeys = () => s.state === 'live' || s.state === 'opening'
  const enqueue = (text: string) => {
    if (takesKeys()) queue += text
    void flush()
  }
  const flush = async () => {
    if (!takesKeys()) queue = ''
    if (sending || !queue || !s.handle || s.state !== 'live') return
    sending = true
    const chunk = queue
    queue = ''
    try {
      await s.handle.write(chunk)
    } catch (e) {
      s.error = errorMessage(e)
      notify(s)
    } finally {
      sending = false
      if (queue) void flush()
    }
  }
  const view = createView({
    onData: enqueue,
    onResize: (cols, rows) => { if (s.state === 'live') void s.handle?.resize(cols, rows).catch(() => { /* the next size catches up */ }) },
    onLink: uri => {
      const profile = profileSummary(s.profileId)
      if (!profile || profile.browserCap === 'ready') showInProfileBrowser(s.profileId, uri)
      else requestProgramPage(s.profileId, uri)
    },
    onBell: () => {
      if (terminalSettings().bell !== 'visual') return
      s.bells += 1
      notify(s)
    },
  })
  s.type = enqueue
  s.output = shellOutput(view.term)
  s.view = view
  return view
}

function onEvent(s: TerminalSession, event: TerminalEvent) {
  if (!current(s)) return
  if (event.kind === 'output') {
    viewOf(s)
    s.output?.write(event.data)
  } else if (event.kind === 'away') {
    s.state = 'away'
    notify(s)
  } else {
    ended(s, event.code)
  }
}

function ended(s: TerminalSession, code: number | null) {
  if (s.state === 'ended') return
  const shown = s.state !== 'away'
  s.state = 'ended'
  if (shown && s.view) s.view.term.write(endedLine(code))
  notify(s)
}

/** Shows the terminal's shell here: the one that runs (its recent output comes
 *  first, on a clean screen), or a new one. */
function connect(s: TerminalSession) {
  // Whatever waited from before (typed while it was live, never sent) belongs
  // to the shell that is gone.
  s.type?.('')
  s.state = 'opening'
  s.error = ''
  notify(s)
  const view = viewOf(s)
  view.term.reset()
  // A new shell opens with the greeting, laid out for the screen's real width
  // once it is fitted in its tab; the core draws it first, and a shell that
  // runs already drops it.
  view.sized.then(() => (current(s) ? keepGreeting(s.profileId, view.term.cols, s.slot) : undefined)).then(() => {
    if (!current(s)) return
    return api.openTerminal(s.profileId, view.term.cols, view.term.rows, e => onEvent(s, e), s.slot)
  }).then(opened => {
    if (!opened) return
    const { handle, away } = opened
    if (!current(s)) {
      if (!away) void handle.close().catch(() => { /* already closed */ })
      return
    }
    s.handle = handle
    s.output?.tellTo(bytes => { void handle.drawn(bytes).catch(() => { /* the shell ended */ }) })
    if (s.state === 'opening') s.state = away ? 'away' : 'live'
    notify(s)
    if (s.state !== 'live') return
    void handle.resize(view.term.cols, view.term.rows).catch(() => { /* the next size catches up */ })
    // Keys typed while it opened.
    s.type?.('')
  }).catch((e: unknown) => {
    s.state = 'failed'
    s.error = errorMessage(e)
    notify(s)
  })
}

function create(profileId: string, slot: number, state: TerminalState): TerminalSession {
  const s: TerminalSession = { profileId, slot, view: null, handle: null, state, error: '', bells: 0, type: null, output: null }
  live.set(keyOf(s), s)
  notify(s)
  return s
}

/** The profile's terminal in `slot`: the known one, or one opened now — the
 *  first here or in its window as the settings say, the others here. */
export async function terminalFor(profileId: string, slot = 1): Promise<TerminalSession> {
  const key = terminalKey(profileId, slot)
  const known = live.get(key)
  if (known) return known
  const settings = await loadTerminalSettings()
  const again = live.get(key)
  if (again) return again
  if (slot === 1 && settings.openIn === 'window') {
    const s = create(profileId, slot, 'away')
    keepGreeting(profileId, WINDOW_COLUMNS)
      .then(() => (current(s) ? api.terminalWindowShow(profileId) : undefined))
      .catch((e: unknown) => {
        if (!current(s)) return
        s.state = 'failed'
        s.error = errorMessage(e)
        notify(s)
      })
    return s
  }
  const s = create(profileId, slot, 'opening')
  connect(s)
  return s
}

/** The known terminal, if any (no shell is opened). */
export function knownTerminal(profileId: string, slot = 1): TerminalSession | undefined {
  return live.get(terminalKey(profileId, slot))
}

/** Moves the profile's first shell into its own window (or raises that window). */
export function showInWindow(profileId: string) {
  const s = live.get(terminalKey(profileId))
  const wasLive = Boolean(s && s.state === 'live')
  api.terminalWindowShow(profileId).then(
    () => {
      if (s && current(s) && s.state === 'live') {
        s.state = 'away'
        notify(s)
      }
    },
    (e: unknown) => {
      if (s && current(s)) {
        if (wasLive && s.state === 'away') s.state = 'live'
        s.error = errorMessage(e)
        notify(s)
      }
      showError(e)
    },
  )
}

/** Brings the first shell back from its window (closing the window does). */
export function bringBack(profileId: string) {
  api.terminalWindowClose(profileId).catch(showError)
}

/** A new shell in place of one that ended. */
export function reopen(profileId: string, slot = 1) {
  const old = live.get(terminalKey(profileId, slot))
  if (old) dispose(old)
  const s = create(profileId, slot, 'opening')
  connect(s)
}

function dispose(s: TerminalSession) {
  if (current(s)) {
    live.delete(keyOf(s))
    runningShells.delete(keyOf(s))
    if (s.slot === 1) {
      inWindow.delete(s.profileId)
      typists.delete(s.profileId)
    }
  }
  s.view?.dispose()
  changed()
}

/** Ends the terminal's shell, here or in its window, and forgets its screen. */
export function closeTerminal(profileId: string, slot = 1) {
  const s = live.get(terminalKey(profileId, slot))
  if (!s) return
  const away = s.state === 'away'
  dispose(s)
  void s.handle?.close().catch(() => { /* it ends with the machine anyway */ })
  if (away && slot === 1) api.terminalWindowClose(profileId, true).catch(showError)
}
setTerminalEnder(closeTerminal)

// Where the core says a first shell is shown, and that a shell ended.
let watching = false
export function watchShells() {
  if (watching) return
  watching = true
  api.onTerminalMoved(({ id, away }) => {
    const s = live.get(terminalKey(id))
    if (away) {
      if (!s) create(id, 1, 'away')
      else if (s.state !== 'away') { s.state = 'away'; notify(s) }
    } else if (s?.state === 'away') {
      connect(s)
    }
  })
  api.onTerminalEnded(key => {
    // One shown here hears its end, with its code, from its own stream.
    const s = live.get(key)
    if (s?.state === 'away') ended(s, null)
  })
}
