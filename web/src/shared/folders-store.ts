/* The folder list, one for the whole window: Overview, Sidebar, Quick Switcher
   and New Profile dialog share the same snapshot and follow `folders` events. */
import { useCallback, useSyncExternalStore } from 'react'

import { api, errorMessage, type FolderColor, type ProfileFolder } from './api'
import { onWinEngineBecameRunnable } from './win-engine-store'

export type FoldersState =
  | { status: 'loading' }
  | { status: 'ready'; folders: ProfileFolder[] }
  | { status: 'error'; message: string }

/** All valid categorical tag indices (`--tag-1..8` in `design-tokens.css`). */
export const FOLDER_COLORS: readonly FolderColor[] = [1, 2, 3, 4, 5, 6, 7, 8]

/** Neutral default folder colour (monochrome in the sidebar unless customized). */
export const DEFAULT_FOLDER_COLOR: FolderColor = 8

/** Static Tailwind classes per colour slot so CSS scanning picks up every token. */
export const FOLDER_TEXT_CLASS: Record<FolderColor, string> = {
  1: 'text-tag-1-foreground',
  2: 'text-tag-2-foreground',
  3: 'text-tag-3-foreground',
  4: 'text-tag-4-foreground',
  5: 'text-tag-5-foreground',
  6: 'text-tag-6-foreground',
  7: 'text-tag-7-foreground',
  8: 'text-tag-8-foreground',
}

/** Calm monochrome icon class by default; custom colour only when explicitly chosen. */
export function folderIconColorClass(color: FolderColor): string {
  return color === DEFAULT_FOLDER_COLOR ? 'text-sidebar-muted-foreground' : FOLDER_TEXT_CLASS[color]
}

export const FOLDER_SWATCH_CLASS: Record<FolderColor, string> = {
  1: 'bg-tag-1',
  2: 'bg-tag-2',
  3: 'bg-tag-3',
  4: 'bg-tag-4',
  5: 'bg-tag-5',
  6: 'bg-tag-6',
  7: 'bg-tag-7',
  8: 'bg-tag-8',
}

let state: FoldersState = { status: 'loading' }
const subscribers = new Set<() => void>()
let following = false
let loadSeq = 0

function set(next: FoldersState) {
  state = next
  for (const s of subscribers) s()
}

function load() {
  const seq = ++loadSeq
  api.listFolders().then(
    folders => { if (seq === loadSeq) set({ status: 'ready', folders }) },
    (error: unknown) => { if (seq === loadSeq) set({ status: 'error', message: errorMessage(error) }) },
  )
}

function follow() {
  if (following) return
  following = true
  api.onFolders(folders => {
    loadSeq += 1
    set({ status: 'ready', folders })
  })
  onWinEngineBecameRunnable(() => {
    if (state.status === 'error') set({ status: 'loading' })
    load()
  })
  load()
}

function subscribe(onChange: () => void) {
  follow()
  subscribers.add(onChange)
  return () => { subscribers.delete(onChange) }
}

/** The folder list from the core, with a way to retry after an error. */
export function useFolders(): { state: FoldersState; folders: ProfileFolder[]; reload: () => void } {
  const current = useSyncExternalStore(subscribe, () => state)
  const reload = useCallback(() => {
    set({ status: 'loading' })
    load()
  }, [])
  return {
    state: current,
    folders: current.status === 'ready' ? current.folders : [],
    reload,
  }
}

/** Re-fetches folders without showing a loading state. */
export function refreshFolders() {
  load()
}
