/* Profile folders: single-level grouping for profiles (mirrors `FolderView`
   in `apps/desktop/src/folders.rs`). */

/** Categorical tag colour index (`1..=8`, matching `--tag-1..8` in `design-tokens.css`). */
export type FolderColor = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8

export type ProfileFolder = {
  id: string
  name: string
  color: FolderColor
}

export type FoldersApi = {
  listFolders(): Promise<ProfileFolder[]>
  createFolder(name: string, color: FolderColor): Promise<ProfileFolder>
  updateFolder(id: string, name: string, color: FolderColor): Promise<ProfileFolder>
  deleteFolder(id: string): Promise<void>
  onFolders(listener: (folders: ProfileFolder[]) => void): () => void
}
