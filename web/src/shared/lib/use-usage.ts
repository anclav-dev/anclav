/* What the machines and the app use of this computer now, read from the core
   every two seconds while a page that shows it is open and the window is seen;
   nothing at all while the window is hidden or no such page is open. The pages
   that show it share one reader; what came before is the app's to keep
   (`api.usageHistory`, 15 minutes, for the charts). While a place that charts it each second
   is shown (the top bar's memory popover, `useFastUsage`), it is read every
   second instead, and back to every two seconds the moment that place goes. */
import { useEffect, useSyncExternalStore } from 'react'

import { api } from '../api'
import type { Usage } from '../api-types'

const EVERY_MS = 2000
/** While a live chart of each second is shown. */
export const FAST_EVERY_MS = 1000

let last: Usage | null = null
/** When the last reading came (ms since 1970). */
let lastAt = 0
const listeners = new Set<() => void>()
let timer: ReturnType<typeof setTimeout> | null = null
let asking = false
let fast = 0

const wanted = () => listeners.size > 0 && !document.hidden

/** How long until the next reading: each second while a live chart is shown. */
export function usageEvery(): number {
  return fast > 0 ? FAST_EVERY_MS : EVERY_MS
}
const getUsage = () => last

function read() {
  timer = null
  if (asking || !wanted()) return
  asking = true
  api.usage()
    .then(u => {
      last = u
      lastAt = Date.now()
      for (const l of listeners) l()
    }, () => undefined)
    .finally(() => {
      asking = false
      if (wanted() && timer === null) timer = setTimeout(read, usageEvery())
    })
}

function stop() {
  if (timer !== null) clearTimeout(timer)
  timer = null
}

function onVisibility() {
  if (document.hidden) stop()
  else if (timer === null) read()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  if (listeners.size === 1) {
    document.addEventListener('visibilitychange', onVisibility)
    read()
  }
  return () => {
    listeners.delete(listener)
    if (listeners.size === 0) {
      document.removeEventListener('visibilitychange', onVisibility)
      stop()
    }
  }
}

/** Reads each second from now on, until the returned release; the next reading
 *  comes at once when the pace quickens, and a slower pace resumes after the
 *  last release (the reading already planned keeps its time). */
export function requestFastUsage(): () => void {
  fast += 1
  if (fast === 1 && timer !== null) {
    clearTimeout(timer)
    timer = setTimeout(read, FAST_EVERY_MS)
  }
  let released = false
  return () => {
    if (released) return
    released = true
    fast -= 1
    if (fast === 0 && timer !== null) {
      clearTimeout(timer)
      timer = setTimeout(read, EVERY_MS)
    }
  }
}

/** Reads each second while the calling component is mounted (and `on`). */
export function useFastUsage(on = true): void {
  useEffect(() => (on ? requestFastUsage() : undefined), [on])
}

/** When the last reading came (ms since 1970; 0 before the first). */
export function lastUsageAt(): number {
  return lastAt
}

/** The last reading (none before the first), kept fresh while mounted. */
export function useUsage(): Usage | null {
  return useSyncExternalStore(subscribe, getUsage, getUsage)
}
