/* The person's process-view layouts as the page holds them: read from the
   page's storage, changed live (a column being resized), and written only
   when a change is done — the one view changed, merged into what is stored,
   so the profile's page and its process window (two pages sharing the
   storage) never overwrite each other's views. What the other page stores
   is taken in as it comes. */
import { useEffect, useState } from 'react'

import { STORAGE_KEYS } from '~/shared/storage'

import type { ProcessTab } from './process-columns'
import { readLayouts, writeLayout, type Layouts, type TabLayout } from './process-layout'

export type LayoutChange = (view: ProcessTab, next: TabLayout, done?: boolean) => void

export function useProcessLayouts(): { layouts: Layouts; change: LayoutChange } {
  const [layouts, setLayouts] = useState<Layouts>(() => readLayouts())
  useEffect(() => {
    const taken = (e: StorageEvent) => { if (e.key === STORAGE_KEYS.processColumns.name) setLayouts(readLayouts()) }
    window.addEventListener('storage', taken)
    return () => window.removeEventListener('storage', taken)
  }, [])
  const change: LayoutChange = (view, next, done = true) => {
    setLayouts(all => ({ ...all, [view]: next }))
    if (done) writeLayout(view, next)
  }
  return { layouts, change }
}
