/* Pending manual server restarts (ADR 0019, Phase 6): servers with
   `auto_start == false` that rebooted while machines were running on them.
   One shared store for Settings → Servers and ProfileHeader, fed by the
   core's `server-restarts` event and updated immediately on Start/Dismiss. */
import { useSyncExternalStore } from 'react'

import { api, type ServerRestartNotice } from './api'

let notices: ServerRestartNotice[] = []
const subscribers = new Set<() => void>()
let unlisten: (() => void) | null = null
let generation = 0

function sameNotice(a: ServerRestartNotice, b: ServerRestartNotice): boolean {
  return a.serverId === b.serverId
    && a.serverName === b.serverName
    && a.profileIds.length === b.profileIds.length
    && a.profileIds.every((id, i) => id === b.profileIds[i])
}

function set(next: ServerRestartNotice[]) {
  generation += 1
  const reused = next.map(item => {
    const prev = notices.find(n => n.serverId === item.serverId)
    return prev && sameNotice(prev, item) ? prev : item
  })
  if (reused.length === notices.length && reused.every((item, i) => item === notices[i])) return
  notices = reused
  for (const notify of subscribers) notify()
}

function subscribe(onChange: () => void): () => void {
  if (subscribers.size === 0) {
    const gen = generation
    unlisten = api.onServerRestarts(set)
    void api.serverRestarts().then(next => {
      if (generation === gen && subscribers.size > 0) set(next)
    }, () => {})
  }
  subscribers.add(onChange)
  return () => {
    subscribers.delete(onChange)
    if (subscribers.size === 0) {
      generation += 1
      unlisten?.()
      unlisten = null
      notices = []
    }
  }
}

/** All pending manual server-restart notices. */
export function useServerRestarts(): ServerRestartNotice[] {
  return useSyncExternalStore(subscribe, () => notices)
}

/** Pending manual-restart notice for one server, if any. */
export function useServerRestartForServer(serverId: string): ServerRestartNotice | undefined {
  return useSyncExternalStore(subscribe, () => notices.find(n => n.serverId === serverId))
}

/** Pending manual-restart notice covering `profileId`, if any. */
export function useServerRestartForProfile(profileId: string): ServerRestartNotice | undefined {
  return useSyncExternalStore(subscribe, () => notices.find(n => n.profileIds.includes(profileId)))
}

/** Starts every pending wanted profile on `serverId` and updates the store. */
export async function startServerRestartWanted(serverId: string): Promise<ServerRestartNotice[]> {
  const next = await api.startServerWanted(serverId)
  set(next)
  return next
}

/** Dismisses the manual-restart notice for `serverId` and updates the store. */
export async function dismissServerRestartNotice(serverId: string): Promise<ServerRestartNotice[]> {
  const next = await api.dismissServerRestart(serverId)
  set(next)
  return next
}

/** Resets cached notices and listeners between unit tests. */
export function resetServerRestartsForTests(): void {
  generation += 1
  unlisten?.()
  unlisten = null
  notices = []
  subscribers.clear()
}
