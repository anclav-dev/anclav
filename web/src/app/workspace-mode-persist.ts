/* Persistence & legacy migration for `workspace-mode-model.ts`.
   Never writes transient browser state (`url`, `requestSeq`, or `surface: 'browser'`)
   or file content to `localStorage`, nor the open file paths of a profile whose
   disk is encrypted (they are the names its encryption keeps from this disk). */
import type { FileTab, ProfileWorkspace, Workspaces } from './workspace-mode-model'

export type PersistedWorkspace = {
  terminalTabs?: number[]
  terminalActive?: number
  terminalSplit?: number | null
  files?: FileTab[]
  activeFile?: string | null
}

const isPositiveInt = (v: unknown): v is number => typeof v === 'number' && Number.isInteger(v) && v >= 1

/** What to write: `isEncrypted` is `undefined` for a profile not known yet
 *  (the list not loaded): its file tabs stay as they were written before
 *  (`previous`), neither added nor dropped until it is known. */
export function persistableWorkspaces(
  state: Workspaces,
  isEncrypted: (profile: string) => boolean | undefined = () => false,
  previous: Record<string, unknown> = {},
): Record<string, PersistedWorkspace> {
  const out: Record<string, PersistedWorkspace> = {}
  for (const [id, ws] of Object.entries(state)) {
    const files = filesToKeep(ws, isEncrypted(id), previous[id])
    if (ws.terminal.tabs.length === 0 && !files.files?.length) continue
    out[id] = {
      terminalTabs: ws.terminal.tabs,
      terminalActive: ws.terminal.activeSlot,
      terminalSplit: ws.terminal.splitSlot,
      ...files,
    }
  }
  return out
}

function filesToKeep(ws: ProfileWorkspace, encrypted: boolean | undefined, before: unknown): PersistedWorkspace {
  if (encrypted === true) return {}
  if (encrypted === false) return { files: ws.files.tabs, activeFile: ws.files.activePath }
  const kept = before && typeof before === 'object' ? (before as PersistedWorkspace) : {}
  return Array.isArray(kept.files) ? { files: kept.files, activeFile: kept.activeFile ?? null } : {}
}

function collectLegacy(groups: unknown[], termSlots: number[], fileTabs: FileTab[]) {
  for (const g of groups) {
    const tabs = g && typeof g === 'object' ? (g as Record<string, unknown>).tabs : null
    if (!Array.isArray(tabs)) continue
    for (const tab of tabs) {
      if (!tab || typeof tab !== 'object') continue
      const rec = tab as Record<string, unknown>
      if (rec.kind === 'terminal' && isPositiveInt(rec.slot) && !termSlots.includes(rec.slot)) termSlots.push(rec.slot)
      else if (rec.kind === 'file' && typeof rec.path === 'string' && rec.path && !fileTabs.some(x => x.path === rec.path)) {
        fileTabs.push(rec.preview === true ? { path: rec.path, preview: true } : { path: rec.path })
      }
    }
  }
}

function restoreOne(raw: unknown): ProfileWorkspace | null {
  if (!raw || typeof raw !== 'object') return null
  const r = raw as Record<string, unknown>
  const termSlots: number[] = []
  const fileTabs: FileTab[] = []
  if (Array.isArray(r.terminalTabs)) {
    for (const s of r.terminalTabs) if (isPositiveInt(s) && !termSlots.includes(s)) termSlots.push(s)
  }
  if (Array.isArray(r.files)) {
    for (const f of r.files) {
      if (f && typeof f === 'object' && typeof (f as Record<string, unknown>).path === 'string') {
        const path = (f as Record<string, unknown>).path as string
        if (path && !fileTabs.some(x => x.path === path)) {
          fileTabs.push((f as Record<string, unknown>).preview === true ? { path, preview: true } : { path })
        }
      }
    }
  }
  if (termSlots.length === 0 && fileTabs.length === 0 && Array.isArray(r.groups)) {
    collectLegacy(r.groups, termSlots, fileTabs)
  }
  if (termSlots.length === 0 && fileTabs.length === 0) return null
  const activeSlot = isPositiveInt(r.terminalActive) && termSlots.includes(r.terminalActive) ? r.terminalActive : (termSlots[0] ?? 1)
  const splitSlot = isPositiveInt(r.terminalSplit) && r.terminalSplit !== activeSlot && termSlots.includes(r.terminalSplit)
    ? r.terminalSplit
    : null
  const activeFile = typeof r.activeFile === 'string' && fileTabs.some(f => f.path === r.activeFile)
    ? r.activeFile
    : (fileTabs[0]?.path ?? null)
  return {
    surface: 'hub',
    surfacePinned: false,
    terminal: { open: false, maximized: false, tabs: termSlots, activeSlot, splitSlot, focusedPane: 'primary' },
    files: { tabs: fileTabs, activePath: activeFile },
    browser: {},
  }
}

export function restoreWorkspaces(raw: unknown): Workspaces {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {}
  const out: Workspaces = {}
  for (const [id, entry] of Object.entries(raw as Record<string, unknown>)) {
    const ws = restoreOne(entry)
    if (ws) out[id] = ws
  }
  return out
}
