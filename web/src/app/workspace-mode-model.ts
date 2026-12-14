/* Per-profile workspace mode state as pure data (`app/workspace-mode-store.ts`
   holds the runtime store and persistence):
   - `surface`: `'hub' | 'files' | 'browser'` (main area below `ProfileTopBar`)
   - `terminal`: bottom multi-tab / 50-50 split / 100%-maximizable drawer
   - `files`: open file tabs + active path for `FilesWorkspace`
   - `browser`: transient navigation request (`url`, `requestSeq`), never persisted */

export type WorkspaceSurface = 'hub' | 'files' | 'browser'
export type TerminalFocus = 'primary' | 'split'
export type FileOpenMode = 'preview' | 'keep' | 'group'

export type TerminalDrawerState = {
  open: boolean
  maximized: boolean
  tabs: number[]
  activeSlot: number
  splitSlot: number | null
  focusedPane: TerminalFocus
}

export type FileTab = {
  path: string
  preview?: boolean
}

export type FilesWorkspaceState = {
  tabs: FileTab[]
  activePath: string | null
}

export type BrowserNavState = {
  url?: string
  requestSeq?: number
}

export type ProfileWorkspace = {
  surface: WorkspaceSurface
  /** True once the user explicitly picked a surface or auto-browser already ran this session. */
  surfacePinned: boolean
  terminal: TerminalDrawerState
  files: FilesWorkspaceState
  browser: BrowserNavState
}

export type Workspaces = Record<string, ProfileWorkspace>

export const DEFAULT_TERMINAL_HEIGHT = 260
export const MIN_TERMINAL_HEIGHT = 160
export const MAX_TERMINAL_HEIGHT_RATIO = 0.75
export const MAX_FALLBACK_TERMINAL_HEIGHT = 640

export const EMPTY_TERMINAL: TerminalDrawerState = {
  open: false,
  maximized: false,
  tabs: [],
  activeSlot: 1,
  splitSlot: null,
  focusedPane: 'primary',
}

export const EMPTY_FILES: FilesWorkspaceState = {
  tabs: [],
  activePath: null,
}

export const EMPTY_WORKSPACE: ProfileWorkspace = {
  surface: 'hub',
  surfacePinned: false,
  terminal: EMPTY_TERMINAL,
  files: EMPTY_FILES,
  browser: {},
}

export function clampTerminalHeight(heightPx: number, workspaceHeightPx?: number): number {
  const max = workspaceHeightPx && workspaceHeightPx > 0
    ? Math.max(MIN_TERMINAL_HEIGHT, Math.floor(workspaceHeightPx * MAX_TERMINAL_HEIGHT_RATIO))
    : MAX_FALLBACK_TERMINAL_HEIGHT
  if (!Number.isFinite(heightPx)) return DEFAULT_TERMINAL_HEIGHT
  return Math.min(max, Math.max(MIN_TERMINAL_HEIGHT, Math.round(heightPx)))
}

export function workspaceOf(state: Workspaces, profile: string): ProfileWorkspace {
  return state[profile] ?? EMPTY_WORKSPACE
}

function nextSlot(tabs: readonly number[]): number {
  const used = new Set(tabs)
  let slot = 1
  while (used.has(slot)) slot += 1
  return slot
}

// ── surface transitions ──────────────────────────────────────────────────

const unmaximize = (t: TerminalDrawerState): TerminalDrawerState => (
  t.maximized ? { ...t, maximized: false } : t
)

export function showHub(ws: ProfileWorkspace): ProfileWorkspace {
  if (ws.surface === 'hub' && ws.surfacePinned && !ws.terminal.maximized) return ws
  return { ...ws, surface: 'hub', surfacePinned: true, terminal: unmaximize(ws.terminal) }
}

export function setSurface(ws: ProfileWorkspace, surface: WorkspaceSurface): ProfileWorkspace {
  if (ws.surface === surface && ws.surfacePinned && !ws.terminal.maximized) return ws
  return { ...ws, surface, surfacePinned: true, terminal: unmaximize(ws.terminal) }
}

export function toggleFiles(ws: ProfileWorkspace): ProfileWorkspace {
  return setSurface(ws, ws.surface === 'files' && !ws.terminal.maximized ? 'hub' : 'files')
}

export function toggleBrowser(ws: ProfileWorkspace): ProfileWorkspace {
  return setSurface(ws, ws.surface === 'browser' && !ws.terminal.maximized ? 'hub' : 'browser')
}

export function openBrowser(ws: ProfileWorkspace, url?: string, requestSeq?: number): ProfileWorkspace {
  const browser = url !== undefined && requestSeq !== undefined
    ? { url, requestSeq }
    : ws.browser
  if (ws.surface === 'browser' && ws.surfacePinned && browser === ws.browser && !ws.terminal.maximized) return ws
  return { ...ws, surface: 'browser', surfacePinned: true, browser, terminal: unmaximize(ws.terminal) }
}

/** Auto-enters `'browser'` mode once for a running `Private Browser` profile if the user
 *  has not explicitly chosen a surface for it in this session. */
export function autoEnterBrowser(ws: ProfileWorkspace): ProfileWorkspace {
  if (ws.surfacePinned || ws.surface !== 'hub') return ws
  return { ...ws, surface: 'browser', surfacePinned: true }
}

/** Detaches from embedded `'browser'` mode (pop-out to standalone window) without closing the browser. */
export function detachBrowser(ws: ProfileWorkspace): ProfileWorkspace {
  if (ws.surface !== 'browser' && !ws.browser.url && !ws.browser.requestSeq) return ws
  return { ...ws, surface: 'hub', surfacePinned: true, browser: {} }
}

// ── bottom terminal drawer transitions ───────────────────────────────────

export function toggleTerminal(ws: ProfileWorkspace): ProfileWorkspace {
  const t = ws.terminal
  if (t.open) return { ...ws, terminal: { ...t, open: false } }
  const tabs = t.tabs.length > 0 ? t.tabs : [1]
  const activeSlot = tabs.includes(t.activeSlot) ? t.activeSlot : tabs[0]
  const splitSlot = t.splitSlot !== null && t.splitSlot !== activeSlot && tabs.includes(t.splitSlot) ? t.splitSlot : null
  return {
    ...ws,
    terminal: { ...t, open: true, tabs, activeSlot, splitSlot, focusedPane: splitSlot ? t.focusedPane : 'primary' },
  }
}

export function hideTerminal(ws: ProfileWorkspace): ProfileWorkspace {
  if (!ws.terminal.open) return ws
  return { ...ws, terminal: { ...ws.terminal, open: false } }
}

/** Ensures slot 1 exists, opens the bottom drawer, and focuses slot 1 (projects, AI sign-in). */
export function showFirstTerminal(ws: ProfileWorkspace): ProfileWorkspace {
  const t = ws.terminal
  const tabs = t.tabs.includes(1) ? t.tabs : [1, ...t.tabs]
  const splitSlot = t.splitSlot === 1
    ? (t.activeSlot !== 1 && tabs.includes(t.activeSlot) ? t.activeSlot : null)
    : (t.splitSlot !== null && tabs.includes(t.splitSlot) ? t.splitSlot : null)
  return {
    ...ws,
    terminal: { ...t, open: true, tabs, activeSlot: 1, splitSlot, focusedPane: 'primary' },
  }
}

export function newTerminalTab(ws: ProfileWorkspace): ProfileWorkspace {
  const t = ws.terminal
  const slot = nextSlot(t.tabs)
  const tabs = [...t.tabs, slot]
  return {
    ...ws,
    terminal: { ...t, open: true, tabs, activeSlot: slot, focusedPane: 'primary' },
  }
}

export function selectTerminalTab(ws: ProfileWorkspace, slot: number): ProfileWorkspace {
  const t = ws.terminal
  if (!t.tabs.includes(slot)) return ws
  if (slot === t.activeSlot) {
    if (t.open && t.focusedPane === 'primary') return ws
    return { ...ws, terminal: { ...t, open: true, focusedPane: 'primary' } }
  }
  if (slot === t.splitSlot) {
    if (t.open && t.focusedPane === 'split') return ws
    return { ...ws, terminal: { ...t, open: true, focusedPane: 'split' } }
  }
  if (t.splitSlot !== null && t.focusedPane === 'split') {
    return { ...ws, terminal: { ...t, open: true, splitSlot: slot } }
  }
  return { ...ws, terminal: { ...t, open: true, activeSlot: slot, focusedPane: 'primary' } }
}

export function focusTerminalPane(ws: ProfileWorkspace, pane: TerminalFocus): ProfileWorkspace {
  const t = ws.terminal
  const nextPane: TerminalFocus = t.splitSlot !== null ? pane : 'primary'
  if (t.focusedPane === nextPane) return ws
  return { ...ws, terminal: { ...t, focusedPane: nextPane } }
}

export function toggleSplitTerminal(ws: ProfileWorkspace): ProfileWorkspace {
  const t = ws.terminal
  if (t.splitSlot !== null) {
    return { ...ws, terminal: { ...t, splitSlot: null, focusedPane: 'primary' } }
  }
  if (t.tabs.length === 0) {
    return {
      ...ws,
      terminal: { ...t, open: true, tabs: [1, 2], activeSlot: 1, splitSlot: 2, focusedPane: 'split' },
    }
  }
  if (t.tabs.length === 1) {
    const second = nextSlot(t.tabs)
    return {
      ...ws,
      terminal: {
        ...t,
        open: true,
        tabs: [t.tabs[0], second],
        activeSlot: t.tabs[0],
        splitSlot: second,
        focusedPane: 'split',
      },
    }
  }
  const activeSlot = t.tabs.includes(t.activeSlot) ? t.activeSlot : t.tabs[0]
  const other = t.tabs.find(s => s !== activeSlot) ?? nextSlot(t.tabs)
  const tabs = t.tabs.includes(other) ? t.tabs : [...t.tabs, other]
  return {
    ...ws,
    terminal: { ...t, open: true, tabs, activeSlot, splitSlot: other, focusedPane: 'split' },
  }
}

export function toggleMaximizeTerminal(ws: ProfileWorkspace): ProfileWorkspace {
  const t = ws.terminal
  if (!t.open) {
    const opened = toggleTerminal(ws)
    return { ...opened, terminal: { ...opened.terminal, maximized: true } }
  }
  return { ...ws, terminal: { ...t, maximized: !t.maximized } }
}

export function closeTerminalTab(ws: ProfileWorkspace, slot: number): ProfileWorkspace {
  const t = ws.terminal
  const at = t.tabs.indexOf(slot)
  if (at === -1) return ws
  const tabs = t.tabs.filter(s => s !== slot)
  if (tabs.length === 0) return { ...ws, terminal: EMPTY_TERMINAL }
  if (slot === t.splitSlot) {
    return { ...ws, terminal: { ...t, tabs, splitSlot: null, focusedPane: 'primary' } }
  }
  if (slot === t.activeSlot) {
    if (t.splitSlot !== null && tabs.includes(t.splitSlot)) {
      return { ...ws, terminal: { ...t, tabs, activeSlot: t.splitSlot, splitSlot: null, focusedPane: 'primary' } }
    }
    const nextActive = tabs[Math.min(at, tabs.length - 1)]
    return { ...ws, terminal: { ...t, tabs, activeSlot: nextActive, splitSlot: null, focusedPane: 'primary' } }
  }
  return { ...ws, terminal: { ...t, tabs } }
}

export function focusedTerminalSlot(ws: ProfileWorkspace): number | null {
  const t = ws.terminal
  if (!t.open || t.tabs.length === 0) return null
  if (t.splitSlot !== null && t.focusedPane === 'split') return t.splitSlot
  return t.tabs.includes(t.activeSlot) ? t.activeSlot : t.tabs[0]
}

// ── files workspace transitions ──────────────────────────────────────────

export function openFile(ws: ProfileWorkspace, path: string, mode: FileOpenMode = 'preview'): ProfileWorkspace {
  const pin = mode !== 'preview'
  const terminal = unmaximize(ws.terminal)
  const idx = ws.files.tabs.findIndex(f => f.path === path)
  if (idx !== -1) {
    const existing = ws.files.tabs[idx]
    const tabs = pin && existing.preview
      ? ws.files.tabs.map((f, i) => (i === idx ? { path: f.path } : f))
      : ws.files.tabs
    return { ...ws, surface: 'files', surfacePinned: true, terminal, files: { tabs, activePath: path } }
  }
  const tab: FileTab = pin ? { path } : { path, preview: true }
  const previewIdx = !pin ? ws.files.tabs.findIndex(f => f.preview) : -1
  const tabs = previewIdx !== -1
    ? ws.files.tabs.map((f, i) => (i === previewIdx ? tab : f))
    : [...ws.files.tabs, tab]
  return { ...ws, surface: 'files', surfacePinned: true, terminal, files: { tabs, activePath: path } }
}

export function pinFile(ws: ProfileWorkspace, path: string): ProfileWorkspace {
  const idx = ws.files.tabs.findIndex(f => f.path === path && f.preview)
  if (idx === -1) return ws
  const tabs = ws.files.tabs.map((f, i) => (i === idx ? { path: f.path } : f))
  return { ...ws, files: { ...ws.files, tabs } }
}

export function activateFile(ws: ProfileWorkspace, path: string): ProfileWorkspace {
  if (ws.files.activePath === path || !ws.files.tabs.some(f => f.path === path)) return ws
  return { ...ws, files: { ...ws.files, activePath: path } }
}

export function closeFile(ws: ProfileWorkspace, path: string): ProfileWorkspace {
  const idx = ws.files.tabs.findIndex(f => f.path === path)
  if (idx === -1) return ws
  const tabs = ws.files.tabs.filter(f => f.path !== path)
  const activePath = ws.files.activePath === path
    ? (tabs[Math.min(idx, tabs.length - 1)]?.path ?? null)
    : ws.files.activePath
  return { ...ws, files: { tabs, activePath } }
}

function rewritePath(path: string, from: string, to: string | null): string | null {
  if (path === from) return to
  const prefix = from === '/' ? '/' : `${from}/`
  if (!path.startsWith(prefix)) return path
  if (to === null) return null
  const tail = path.slice(prefix.length)
  return to === '/' ? `/${tail}` : `${to}/${tail}`
}

export function moveFile(ws: ProfileWorkspace, from: string, to: string | null): ProfileWorkspace {
  const seen = new Set<string>()
  const tabs: FileTab[] = []
  let changed = false
  for (const tab of ws.files.tabs) {
    const next = rewritePath(tab.path, from, to)
    if (next !== tab.path) changed = true
    if (next === null || seen.has(next)) continue
    seen.add(next)
    tabs.push(tab.preview ? { path: next, preview: true } : { path: next })
  }
  const activeMoved = ws.files.activePath ? rewritePath(ws.files.activePath, from, to) : null
  if (!changed) return ws
  const activePath = activeMoved && seen.has(activeMoved) ? activeMoved : (tabs[0]?.path ?? null)
  return { ...ws, files: { tabs, activePath } }
}
