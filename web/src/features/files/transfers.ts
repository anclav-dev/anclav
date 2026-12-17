/* File transfers for a profile: downloads to this computer and uploads into
   the machine, each with progress and a cancel control. Stored per profile so
   downloads started from a `FilePane` appear in `FileExplorer`'s bottom
   transfer rows too. Uploads of one pick go one after another; when a name is
   in the folder already the pick waits for the person to agree to replace it,
   or is dropped. */
import { useCallback, useSyncExternalStore } from 'react'

import { api, type ClipboardFallbackFile, type FileEntry, type PickedFile } from '~/shared/api'
import { t } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

import { join, names } from './paths'

export type Transfer = {
  id: string
  name: string
  direction: 'down' | 'up'
  done: number
  total: number | null
}

/** Uploads waiting for the person to agree to replace what is there. */
export type Pending = { folder: string; files: PickedFile[]; clashes: string[] }

type ProfileTransfers = { list: Transfer[]; pending: Pending | null }

const EMPTY: ProfileTransfers = { list: [], pending: null }
const byProfile = new Map<string, ProfileTransfers>()
const watchers = new Set<() => void>()

let next = 0
function transferId(): string {
  next += 1
  return `t${Date.now().toString(36)}-${next}`
}

function subscribe(fn: () => void) {
  watchers.add(fn)
  return () => { watchers.delete(fn) }
}

function current(profileId: string): ProfileTransfers {
  return byProfile.get(profileId) ?? EMPTY
}

function patchProfile(profileId: string, step: (prev: ProfileTransfers) => ProfileTransfers) {
  const prev = current(profileId)
  const updated = step(prev)
  if (updated === prev) return
  if (updated.list.length === 0 && updated.pending === null) byProfile.delete(profileId)
  else byProfile.set(profileId, updated)
  for (const fn of watchers) fn()
}

async function track(
  profileId: string,
  name: string,
  direction: Transfer['direction'],
  run: (id: string, onProgress: (e: { done: number; total: number | null }) => void) => Promise<boolean>,
) {
  const id = transferId()
  patchProfile(profileId, s => ({ ...s, list: [...s.list, { id, name, direction, done: 0, total: null }] }))
  try {
    await run(id, e => {
      patchProfile(profileId, s => ({
        ...s,
        list: s.list.map(x => (x.id === id ? { ...x, done: e.done, total: e.total } : x)),
      }))
    })
  } catch (e) {
    showError(e)
  } finally {
    patchProfile(profileId, s => ({ ...s, list: s.list.filter(x => x.id !== id) }))
  }
}

/** Downloads a file or folder from the machine to this computer, tracked under
 *  `profileId` so progress shows in `FileExplorer`. */
export function downloadFile(profileId: string, path: string, folder = false) {
  const name = names(path).at(-1) ?? path
  void track(profileId, name, 'down', (id, onProgress) =>
    api.filesDownload(profileId, path, folder, t('Copy to this computer'), id, onProgress))
}

export function forgetTransfers(profileId: string) {
  const prev = byProfile.get(profileId)
  if (!prev) return
  byProfile.delete(profileId)
  if (prev.pending && prev.pending.files.length > 0) {
    void api.filesDiscardUploads(prev.pending.files.map(f => f.token)).catch(() => {})
  }
  for (const fn of watchers) fn()
}

export function useTransfers(profileId: string, onChanged: (folder: string) => void) {
  const { list, pending } = useSyncExternalStore(subscribe, () => current(profileId))

  const download = useCallback((folder: string, entry: FileEntry) => {
    downloadFile(profileId, join(folder, entry.name), entry.kind === 'folder')
  }, [profileId])

  const send = useCallback(async (folder: string, files: PickedFile[], replace: Set<string>) => {
    for (const f of files) {
      await track(profileId, f.name, 'up', (id, onProgress) =>
        api.filesUpload(profileId, folder, f.token, replace.has(f.name), id, onProgress))
    }
    onChanged(folder)
  }, [profileId, onChanged])

  const enqueue = useCallback((folder: string, present: FileEntry[], files: PickedFile[]) => {
    if (files.length === 0) return
    const taken = new Set(present.map(e => e.name))
    const clashes = files.map(f => f.name).filter(n => taken.has(n))
    if (clashes.length > 0) {
      const prevTokens = current(profileId).pending?.files.map(f => f.token) ?? []
      patchProfile(profileId, s => ({ ...s, pending: { folder, files, clashes } }))
      if (prevTokens.length > 0) void api.filesDiscardUploads(prevTokens).catch(() => {})
    } else {
      void send(folder, files, new Set())
    }
  }, [profileId, send])

  /** Picks files on this computer for `folder`, whose entries are `present`. */
  const upload = useCallback((folder: string, present: FileEntry[]) => {
    api.filesPickUploads(t('Add files from this computer')).then(files => {
      enqueue(folder, present, files)
    }, showError)
  }, [enqueue])

  /** Pastes host clipboard files or a raw clipboard image into `folder`. */
  const paste = useCallback((folder: string, present: FileEntry[], fallback?: ClipboardFallbackFile[]) => {
    api.filesPasteClipboard(fallback).then(files => {
      if (files.length === 0) {
        showToast(t('No files or image in the clipboard'), 'info')
        return
      }
      enqueue(folder, present, files)
    }, showError)
  }, [enqueue])

  /** Replaces what is there, or uploads nothing of the pick. */
  const answer = useCallback((replace: boolean) => {
    const waiting = current(profileId).pending
    if (!waiting) return
    patchProfile(profileId, s => ({ ...s, pending: null }))
    if (replace) void send(waiting.folder, waiting.files, new Set(waiting.clashes))
    else if (waiting.files.length > 0) {
      void api.filesDiscardUploads(waiting.files.map(f => f.token)).catch(() => {})
    }
  }, [profileId, send])

  const cancel = useCallback((id: string) => { api.filesCancel(id).catch(showError) }, [])

  return { list, pending, download, upload, paste, answer, cancel }
}
