/* A profile's files (ADR 0017): the right-panel file explorer and the
   first-class Work Area file preview pane (loaded on first open). */
import { lazy } from 'react'

export { forgetFileExplorer } from './explorer-memory'
export { disambiguatedFolders } from './paths'
export const FileExplorer = lazy(() => import('./FileExplorer').then(m => ({ default: m.FileExplorer })))
export type { ExplorerReveal } from './FileExplorer'
export type { OpenMode } from './tree-model'
export const FilePane = lazy(() => import('./FilePane').then(m => ({ default: m.FilePane })))
