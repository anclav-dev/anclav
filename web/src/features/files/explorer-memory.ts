/* Per-profile tree state remembered while the app runs (open folders, selected
   row, active root defaulting to `/`). Closing or hiding the right panel
   preserves it; deleting the profile forgets it. */
import type { FileRoot } from '~/shared/api'

import { forgetTransfers } from './transfers'

export type ExplorerMemory = {
  folders: string[]
  picked: string | null
  root: FileRoot
}

const memory = new Map<string, ExplorerMemory>()

export function explorerMemory(profileId: string): ExplorerMemory {
  return memory.get(profileId) ?? { folders: [], picked: null, root: 'root' }
}

export function keepExplorerMemory(profileId: string, kept: ExplorerMemory) {
  memory.set(profileId, kept)
}

/** Forgets remembered tree state and transfers for a profile (profile deleted
 *  or test reset). */
export function forgetFileExplorer(profileId: string) {
  memory.delete(profileId)
  forgetTransfers(profileId)
}
