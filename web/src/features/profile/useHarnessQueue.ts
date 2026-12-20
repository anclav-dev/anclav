/* FIFO install/update/remove queue for AI agent harnesses on a profile
   (`ProvidersSection.tsx`): clicking Install/Update/Remove on multiple agents
   in a row drains them sequentially without locking out other agents' buttons. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, type HarnessesView } from '~/shared/api'

import { beginWork, publishHarnessesView } from './machine-work'
import type { HarnessQueueItem } from './providers-work'

export function useHarnessQueue({
  profileId,
  onView,
  onFailure,
  onClearFailure,
}: {
  profileId: string
  onView: (view: HarnessesView) => void
  onFailure: (part: string, error: unknown) => void
  onClearFailure: (part: string) => void
}) {
  const [active, setActive] = useState<HarnessQueueItem | null>(null)
  const [queued, setQueued] = useState<readonly HarnessQueueItem[]>([])
  const activeRef = useRef<HarnessQueueItem | null>(null)
  const queueRef = useRef<HarnessQueueItem[]>([])
  const genRef = useRef(0)

  const [prevProfileId, setPrevProfileId] = useState(profileId)
  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setActive(null)
    setQueued([])
  }

  useEffect(() => {
    const gen = ++genRef.current
    activeRef.current = null
    queueRef.current = []
    return () => {
      if (genRef.current === gen) genRef.current += 1
      activeRef.current = null
      queueRef.current = []
    }
  }, [profileId])

  const runQueue = useCallback(async (gen: number) => {
    while (gen === genRef.current && queueRef.current.length > 0) {
      const next = queueRef.current.shift() ?? null
      if (!next) break
      activeRef.current = next
      setActive(next)
      setQueued([...queueRef.current])

      const part = `${next.id}:version`
      onClearFailure(part)
      const done = beginWork(profileId)
      try {
        const view = await api.changeHarness(profileId, next.id, next.action)
        publishHarnessesView(profileId, view)
        if (gen === genRef.current) onView(view)
      } catch (error: unknown) {
        if (gen === genRef.current) onFailure(part, error)
      } finally {
        done()
      }
    }
    if (gen === genRef.current) {
      activeRef.current = null
      setActive(null)
      setQueued([])
    }
  }, [profileId, onView, onFailure, onClearFailure])

  const enqueue = useCallback((id: string, action: 'install' | 'remove') => {
    if (activeRef.current?.id === id || queueRef.current.some(item => item.id === id)) return
    queueRef.current.push({ id, action })
    if (activeRef.current === null) {
      void runQueue(genRef.current)
    } else {
      setQueued([...queueRef.current])
    }
  }, [runQueue])

  return {
    activeBusy: active ? `${active.id}:${active.action}` : null,
    queued,
    enqueue,
  }
}
