/* Sample folders for the browser preview (`api-preview.ts`): two folders in
   memory so the Overview tabs, sidebar groups, ⌘K switcher and New Profile
   dialog can all be exercised without a core. */
import type { FolderColor, FoldersApi, ProfileFolder } from './api-types'
import { CoreError } from './core-errors'

const FOLDER_NAME_MAX = 40
const FOLDERS_MAX = 32

let folders: ProfileFolder[] = [
  { id: 'a1b2c3d4e501', name: 'Work', color: 8 },
  { id: 'a1b2c3d4e502', name: 'Personal', color: 3 },
]
let nextId = 3
const folderListeners = new Set<(all: ProfileFolder[]) => void>()

function emit() {
  const snapshot = folders.map(f => ({ ...f }))
  for (const listener of folderListeners) listener(snapshot)
}

function validateName(raw: string, excludeId?: string): string {
  const name = raw.trim()
  if (!name) throw new CoreError({ kind: 'invalid', code: 'folderValue', params: { why: 'empty' }, field: 'name' })
  if ([...name].length > FOLDER_NAME_MAX) {
    throw new CoreError({ kind: 'invalid', code: 'folderValue', params: { why: 'tooLong', max: String(FOLDER_NAME_MAX) }, field: 'name' })
  }
  if (/[\p{Cc}]/u.test(name)) {
    throw new CoreError({ kind: 'invalid', code: 'folderValue', params: { why: 'control' }, field: 'name' })
  }
  const lower = name.toLowerCase()
  if (folders.some(f => f.id !== excludeId && f.name.toLowerCase() === lower)) {
    throw new CoreError({ kind: 'exists', code: 'folderExists', params: { name }, field: 'name' })
  }
  return name
}

function validateColor(color: number): FolderColor {
  if (!Number.isInteger(color) || color < 1 || color > 8) {
    throw new CoreError({ kind: 'invalid', code: 'folderValue', params: { why: 'color' } })
  }
  return color as FolderColor
}

export function previewFolderExists(id: string): boolean {
  return folders.some(f => f.id === id)
}

export function previewFoldersApi(
  later: <T>(value: T) => Promise<T>,
  onDeleted: (folderId: string) => void,
): FoldersApi {
  return {
    listFolders: () => later(folders.map(f => ({ ...f }))),
    async createFolder(rawName, rawColor) {
      const name = validateName(rawName)
      const color = validateColor(rawColor)
      if (folders.length >= FOLDERS_MAX) {
        throw new CoreError({ kind: 'invalid', code: 'folderValue', params: { why: 'tooMany', max: String(FOLDERS_MAX) } })
      }
      const created: ProfileFolder = {
        id: `a1b2c3d4${String(nextId++).padStart(4, '0')}`,
        name,
        color,
      }
      folders = [...folders, created]
      emit()
      return later({ ...created })
    },
    async updateFolder(id, rawName, rawColor) {
      const idx = folders.findIndex(f => f.id === id)
      if (idx === -1) throw new CoreError({ kind: 'notFound', code: 'folderNotFound' })
      const name = validateName(rawName, id)
      const color = validateColor(rawColor)
      const updated: ProfileFolder = { id, name, color }
      folders = folders.map(f => (f.id === id ? updated : f))
      emit()
      return later({ ...updated })
    },
    async deleteFolder(id) {
      if (!folders.some(f => f.id === id)) throw new CoreError({ kind: 'notFound', code: 'folderNotFound' })
      folders = folders.filter(f => f.id !== id)
      emit()
      onDeleted(id)
      return later(undefined)
    },
    onFolders(listener) {
      folderListeners.add(listener)
      return () => { folderListeners.delete(listener) }
    },
  }
}
