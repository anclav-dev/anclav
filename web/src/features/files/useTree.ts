/* The tree's folders as read from the machine, one at a time as they unfold
   (names and sizes, no content), and which are unfolded. A change in a
   folder reads it again; «Reload» reads every one shown. */
import { useCallback, useEffect, useEffectEvent, useState } from 'react'

import { api, type FileRoot } from '~/shared/api'

import { within, type Read } from './tree-model'

export function useTree(profileId: string, root: string, rootKind: FileRoot, initiallyOpen: readonly string[]) {
  const [read, setRead] = useState<Map<string, Read>>(new Map())
  const [open, setOpen] = useState<Set<string>>(() => new Set(initiallyOpen))

  const load = useCallback((path: string) => {
    api.filesList(profileId, path, rootKind).then(
      l => setRead(r => new Map(r).set(path, { entries: l.entries, more: l.more, unnamed: l.unnamed })),
      (e: unknown) => setRead(r => new Map(r).set(path, { error: e instanceof Error ? e.message : String(e) })),
    )
  }, [profileId, rootKind])

  // The root and the folders unfolded before (a pane shown again).
  const first = useEffectEvent(() => {
    load(root)
    for (const path of open) if (within(root, path)) load(path)
  })
  useEffect(() => first(), [profileId, root])

  const unfold = (path: string, on: boolean) => {
    setOpen(o => {
      const next = new Set(o)
      if (on) next.add(path)
      else next.delete(path)
      return next
    })
    if (on && !read.has(path)) load(path)
  }
  const unfoldAll = (paths: readonly string[]) => {
    setOpen(o => new Set([...o, ...paths]))
    for (const path of paths) if (!read.has(path)) load(path)
  }
  const reload = () => {
    load(root)
    for (const path of open) if (within(root, path)) load(path)
  }
  return { read, open, load, unfold, unfoldAll, foldAll: () => setOpen(new Set()), reload }
}
