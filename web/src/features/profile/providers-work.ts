/* What the «Providers» sections share: one thing at a time (`<part>:<action>`),
   and where the last failure shows (`<part>`). */
import type { ReactNode } from 'react'

import type { HarnessAction, HarnessRow, HarnessesView, PresetView } from '~/shared/api'

export type HarnessQueueItem = { id: string; action: 'install' | 'remove' }

export type Work = {
  busy: string | null
  /** Harness actions queued behind the currently running install/remove. */
  queued?: readonly HarnessQueueItem[]
  failed: (part: string) => ReactNode
  harness: (h: HarnessRow, action: HarnessAction) => void
  key: (part: string, provider: string, key: string | null) => Promise<boolean> | void
  preset: (p: PresetView, on: boolean) => void
  /** Any change that answers with the section's view. */
  change: (part: string, ask: () => Promise<HarnessesView>) => Promise<boolean> | void
}
