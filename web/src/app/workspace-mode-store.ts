/* Per-profile workspace mode store (`workspace-mode-model` holds pure rules):
   - Tracks `surface` (`'hub' | 'files' | 'browser'`), bottom `TerminalDrawer`
     tabs/split/maximize/height, open `FilesWorkspace` tabs, and transient
     `BrowserWorkspace` navigation requests per profile.
   - Persists terminal slots, file paths (not of encrypted profiles), and
     terminal drawer height in `STORAGE_KEYS`; never persists transient
     browser URLs or file content.
   - Closing a running terminal tab asks via `CloseGuard` first; hiding the
     terminal drawer or switching away from Browser/Files preserves running
     shells and browser sessions cleanly. */
import { useSyncExternalStore } from 'react'

import { forgetFileExplorer } from '~/features/files'
import { closeTerminal, closingAsks } from '~/features/terminal'
import { api } from '~/shared/api'
import { forgetHubLayout, pruneHubLayouts } from '~/shared/hub-layout-store'
import { profileSummary, useProfileState } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { STORAGE_KEYS, readStored, removeStored, writeStored, writeStoredJson } from '~/shared/storage'
import { showError } from '~/shared/ui/error-toast'

import { forgetProfileSettings, pruneProfileSettings } from './profile-configure'
import * as model from './workspace-mode-model'
import type { FileOpenMode, ProfileWorkspace, TerminalFocus, Workspaces } from './workspace-mode-model'
import { persistableWorkspaces, restoreWorkspaces } from './workspace-mode-persist'

let state: Workspaces = {}
let browserNavSeq = 0
let terminalHeightPx = model.DEFAULT_TERMINAL_HEIGHT
const watchers = new Set<() => void>()
const heightWatchers = new Set<() => void>()

function readStoredHeight(): number {
  const raw = readStored(STORAGE_KEYS.terminalHeight)
  if (!raw) return model.DEFAULT_TERMINAL_HEIGHT
  const parsed = Number(raw)
  return Number.isFinite(parsed) ? model.clampTerminalHeight(parsed) : model.DEFAULT_TERMINAL_HEIGHT
}

/** Restores persisted workspace layout & terminal drawer height on launch. */
export function startWorkspaces() {
  let raw: unknown = null
  try {
    raw = JSON.parse(readStored(STORAGE_KEYS.workAreas) ?? 'null')
  } catch { /* unreadable: defaults */ }
  state = restoreWorkspaces(raw)
  terminalHeightPx = readStoredHeight()
}

function subscribe(fn: () => void) {
  watchers.add(fn)
  return () => { watchers.delete(fn) }
}

function subscribeHeight(fn: () => void) {
  heightWatchers.add(fn)
  return () => { heightWatchers.delete(fn) }
}

export function useWorkspace(profile: string | null): ProfileWorkspace {
  return useSyncExternalStore(
    subscribe,
    () => (profile ? model.workspaceOf(state, profile) : model.EMPTY_WORKSPACE),
  )
}

export function workspaceNow(profile: string): ProfileWorkspace {
  return model.workspaceOf(state, profile)
}

export function useTerminalHeight(): number {
  return useSyncExternalStore(subscribeHeight, () => terminalHeightPx)
}

export function setTerminalHeight(heightPx: number, workspaceHeightPx?: number) {
  const next = model.clampTerminalHeight(heightPx, workspaceHeightPx)
  if (next === terminalHeightPx) return
  terminalHeightPx = next
  writeStored(STORAGE_KEYS.terminalHeight, String(next))
  for (const fn of heightWatchers) fn()
}

export function resetTerminalHeight() {
  terminalHeightPx = model.DEFAULT_TERMINAL_HEIGHT
  removeStored(STORAGE_KEYS.terminalHeight)
  for (const fn of heightWatchers) fn()
}

/** Writes the work areas; a profile's open file paths only once its list
 *  entry says it is not encrypted (`persistableWorkspaces`). */
function persist(next: Workspaces) {
  let previous: Record<string, unknown> = {}
  try {
    const raw = JSON.parse(readStored(STORAGE_KEYS.workAreas) ?? '{}') as unknown
    if (raw && typeof raw === 'object' && !Array.isArray(raw)) previous = raw as Record<string, unknown>
  } catch { /* unreadable: nothing to keep */ }
  writeStoredJson(STORAGE_KEYS.workAreas, persistableWorkspaces(next, id => profileSummary(id)?.encrypted, previous))
}

function save(next: Workspaces) {
  if (next === state) return
  state = next
  persist(next)
  for (const fn of watchers) fn()
}

function update(profile: string, step: (ws: ProfileWorkspace) => ProfileWorkspace) {
  const before = model.workspaceOf(state, profile)
  const after = step(before)
  if (after !== before) save({ ...state, [profile]: after })
}

// ── file explorer signals (reveal file in tree, focus filter input) ─────

export type RevealRequest = { path: string; seq: number }

let signalSeq = 0
const pendingReveal = new Map<string, RevealRequest>()
const pendingFilter = new Map<string, number>()
const startingForTerminal = new Set<string>()
let watchingTerminalStarts = false
const signalWatchers = new Set<() => void>()

function notifySignals() {
  for (const fn of signalWatchers) fn()
}

function subscribeSignals(fn: () => void) {
  signalWatchers.add(fn)
  return () => { signalWatchers.delete(fn) }
}

/** Enters `'files'` mode and asks `FileExplorer` to reveal `path`. */
export function revealFile(profile: string, path: string) {
  update(profile, ws => model.setSurface(ws, 'files'))
  signalSeq += 1
  pendingReveal.set(profile, { path, seq: signalSeq })
  notifySignals()
}

/** Enters `'files'` mode and focuses `FileExplorer`'s filter input (⇧⌘F). */
export function focusFiles(profile: string) {
  update(profile, ws => model.setSurface(ws, 'files'))
  signalSeq += 1
  pendingFilter.set(profile, signalSeq)
  notifySignals()
}

export function usePendingReveal(profile: string): RevealRequest | null {
  return useSyncExternalStore(subscribeSignals, () => pendingReveal.get(profile) ?? null)
}

export function clearReveal(profile: string) {
  if (pendingReveal.delete(profile)) notifySignals()
}

export function usePendingFocusFiles(profile: string): number {
  return useSyncExternalStore(subscribeSignals, () => pendingFilter.get(profile) ?? 0)
}

export function clearFocusFiles(profile: string) {
  if (pendingFilter.delete(profile)) notifySignals()
}

function ensureTerminalStartWatch() {
  if (watchingTerminalStarts) return
  watchingTerminalStarts = true
  api.onMachineError(e => {
    if (startingForTerminal.delete(e.id)) notifySignals()
  })
  api.onProfiles(list => {
    let changed = false
    for (const p of list) {
      if (p.state !== 'stopped' && p.state !== 'failed' && startingForTerminal.delete(p.id)) changed = true
    }
    if (changed) notifySignals()
  })
}

export function clearTerminalAutoStart(profile: string) {
  if (startingForTerminal.delete(profile)) notifySignals()
}

export function useTerminalAutoStarting(profile: string): boolean {
  const pending = useSyncExternalStore(subscribeSignals, () => startingForTerminal.has(profile))
  const current = useProfileState(profile)
  return pending && (current === undefined || current === 'stopped' || current === 'failed')
}

/** Starts a stopped/failed machine for the terminal drawer without duplicate starts.
 *  Keeps the pending indicator active until the machine state leaves `stopped`/`failed`,
 *  start is cancelled/rejected, or `onMachineError` fires. */
export function startMachineForTerminal(profile: string) {
  const current = profileSummary(profile)?.state
  if (current !== 'stopped' && current !== 'failed') return
  if (startingForTerminal.has(profile)) return
  ensureTerminalStartWatch()
  startingForTerminal.add(profile)
  notifySignals()
  void startMachineWithCheck(profile).then(
    started => {
      if (!started && startingForTerminal.delete(profile)) notifySignals()
    },
    (e: unknown) => {
      if (startingForTerminal.delete(profile)) notifySignals()
      showError(e)
    },
  )
}

/** Toggles the bottom terminal drawer; opening it on a stopped VM auto-starts the machine. */
export function toggleTerminalAndStart(profile: string) {
  const wasOpen = model.workspaceOf(state, profile).terminal.open
  update(profile, model.toggleTerminal)
  if (!wasOpen) startMachineForTerminal(profile)
}

/** Opens a new terminal tab and auto-starts the VM when stopped. */
export function newTerminalAndStart(profile: string) {
  update(profile, model.newTerminalTab)
  startMachineForTerminal(profile)
}

// ── actions ──────────────────────────────────────────────────────────────

export const workspaces = {
  showHub: (profile: string) => update(profile, model.showHub),
  toggleFiles: (profile: string) => update(profile, model.toggleFiles),
  toggleBrowser: (profile: string) => update(profile, model.toggleBrowser),
  openBrowser: (profile: string, url?: string) => {
    const seq = url !== undefined ? ++browserNavSeq : undefined
    update(profile, ws => model.openBrowser(ws, url, seq))
  },
  autoEnterBrowser: (profile: string) => update(profile, model.autoEnterBrowser),
  detachBrowser: (profile: string) => update(profile, model.detachBrowser),
  toggleTerminal: (profile: string) => update(profile, model.toggleTerminal),
  showTerminal: (profile: string) => update(profile, model.showFirstTerminal),
  hideTerminal: (profile: string) => update(profile, model.hideTerminal),
  newTerminal: (profile: string) => update(profile, model.newTerminalTab),
  selectTerminal: (profile: string, slot: number) => update(profile, ws => model.selectTerminalTab(ws, slot)),
  focusTerminalPane: (profile: string, pane: TerminalFocus) => update(profile, ws => model.focusTerminalPane(ws, pane)),
  toggleSplitTerminal: (profile: string) => update(profile, model.toggleSplitTerminal),
  toggleMaximizeTerminal: (profile: string) => update(profile, model.toggleMaximizeTerminal),
  openFile: (profile: string, path: string, mode: FileOpenMode = 'preview') =>
    update(profile, ws => model.openFile(ws, path, mode)),
  pinFile: (profile: string, path: string) => update(profile, ws => model.pinFile(ws, path)),
  activateFile: (profile: string, path: string) => update(profile, ws => model.activateFile(ws, path)),
  closeFile: (profile: string, path: string) => update(profile, ws => model.closeFile(ws, path)),
  moveFile: (profile: string, from: string, to: string | null) => update(profile, ws => model.moveFile(ws, from, to)),
  revealFile,
  focusFiles,
}

/** Closes a terminal tab and ends its shell, asking via `CloseGuard` first while running. */
export function closeTerminalTab(profile: string, slot: number) {
  const ws = model.workspaceOf(state, profile)
  if (!ws.terminal.tabs.includes(slot)) return
  const run = () => {
    closeTerminal(profile, slot)
    update(profile, cur => model.closeTerminalTab(cur, slot))
  }
  if (closingAsks(profile, slot)) setAsking({ run })
  else run()
}

/** Explicitly stops the profile's running guest browser and returns to Control Hub. */
export function closeBrowser(profile: string) {
  void api.browserClose(profile).catch(() => {})
  update(profile, model.detachBrowser)
}

/** ⌘W: closes the focused terminal tab (when terminal is active/focused) or active file tab. */
export function closeFocused(profile: string | null) {
  if (!profile) return
  const ws = model.workspaceOf(state, profile)
  const inTerminal = typeof document !== 'undefined'
    && document.activeElement instanceof Element
    && Boolean(document.activeElement.closest('[data-terminal-drawer]'))
  const termSlot = model.focusedTerminalSlot(ws)
  if (termSlot !== null && (ws.terminal.maximized || inTerminal || ws.surface === 'hub')) {
    closeTerminalTab(profile, termSlot)
    return
  }
  if (ws.surface === 'files' && ws.files.activePath) {
    workspaces.closeFile(profile, ws.files.activePath)
    return
  }
  if (termSlot !== null) closeTerminalTab(profile, termSlot)
}

/** Ends all terminal shells for a deleted profile and forgets its workspace state. */
function drop(profile: string) {
  const ws = model.workspaceOf(state, profile)
  for (const slot of ws.terminal.tabs) closeTerminal(profile, slot)
  forgetFileExplorer(profile)
  forgetHubLayout(profile)
  forgetProfileSettings(profile)
  pendingReveal.delete(profile)
  pendingFilter.delete(profile)
  startingForTerminal.delete(profile)
  const { [profile]: _gone, ...rest } = state
  save(rest)
}

export function followProfiles(ids: ReadonlySet<string>) {
  for (const profile of Object.keys(state)) if (!ids.has(profile)) drop(profile)
  pruneHubLayouts(ids)
  pruneProfileSettings(ids)
  // The list is known now: drop paths an earlier version wrote for encrypted profiles.
  persist(state)
}

export function dropProfile(profile: string) {
  if (profile in state) drop(profile)
  else {
    forgetFileExplorer(profile)
    forgetHubLayout(profile)
    forgetProfileSettings(profile)
    pendingReveal.delete(profile)
    pendingFilter.delete(profile)
    startingForTerminal.delete(profile)
  }
}

// ── closing confirmation (`CloseGuard`) ──────────────────────────────────

let asking: { run: () => void } | null = null
const askWatchers = new Set<() => void>()

function setAsking(next: typeof asking) {
  asking = next
  for (const fn of askWatchers) fn()
}

export function useClosing() {
  return useSyncExternalStore(
    fn => { askWatchers.add(fn); return () => { askWatchers.delete(fn) } },
    () => asking,
  )
}

export function stopAsking() {
  setAsking(null)
}
