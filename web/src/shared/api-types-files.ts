/* The machine's files as the core shows them (apps/desktop/src/files.rs,
   files_transfer.rs; ADR 0017); part of `api-types.ts`. Names and paths come
   from the machine: shown with `VisibleText`, never trusted. */

export type FileKind = 'file' | 'folder' | 'other'

/** Which root directory the file explorer is anchored to (`~`, `/tmp`, or `/`). */
export type FileRoot = 'home' | 'tmp' | 'root'

export type FileEntry = {
  name: string
  /** What it is; a link is what it leads to (`other` when it leads nowhere). */
  kind: FileKind
  link: boolean
  size: number
  /** Seconds since 1970, as the machine says. */
  modified: number | null
}

/** A folder's entries, folders first; `more` past the cap, `unnamed` whose
 *  names are not text. */
export type FileListing = { entries: FileEntry[]; more: number; unnamed: number }

export type FilePreview =
  /** Text up to `next`; more while `next` is below `size`. */
  | { kind: 'text'; text: string; next: number; size: number }
  | { kind: 'image'; mime: string; data: string; size: number }
  | { kind: 'tooLarge'; size: number }
  | { kind: 'nothing'; size: number }

/** A file of this computer picked to upload, by token. */
export type PickedFile = { token: string; name: string; size: number }

/** Fallback file metadata from a browser `paste` event (non-Tauri preview only). */
export type ClipboardFallbackFile = { name: string; size: number }

export type TransferEvent = { done: number; total: number | null }

export type FilesApi = {
  filesHome(id: string): Promise<string>
  filesList(id: string, path: string, root?: FileRoot): Promise<FileListing>
  filesPreview(id: string, path: string, offset: number, root?: FileRoot): Promise<FilePreview>
  filesMakeFolder(id: string, folder: string, name: string, root?: FileRoot): Promise<void>
  filesRename(id: string, path: string, name: string, root?: FileRoot): Promise<void>
  filesDelete(id: string, path: string, root?: FileRoot): Promise<void>
  /** Saves `path` where the person picks; false when they did not, or cancelled. */
  filesDownload(id: string, path: string, folder: boolean, title: string, transfer: string,
    onProgress: (e: TransferEvent) => void): Promise<boolean>
  filesPickUploads(title: string): Promise<PickedFile[]>
  filesPasteClipboard(fallback?: ClipboardFallbackFile[]): Promise<PickedFile[]>
  filesDiscardUploads(tokens: string[]): Promise<void>
  filesUpload(id: string, folder: string, token: string, overwrite: boolean, transfer: string,
    onProgress: (e: TransferEvent) => void): Promise<boolean>
  filesCancel(transfer: string): Promise<void>
}
