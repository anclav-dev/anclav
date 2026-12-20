/* Reactive store syncing Windows WSL2 / nested KVM readiness across UI surfaces
   (`WinEngineBanner`, `App` ImageGate gating, and `NewProfileDialog`). */
import { useSyncExternalStore } from 'react'

import { canUseRemoteServers, isWindowsDesktop, type WslReadiness } from './win-bridge'

let readiness: WslReadiness | null = null
let eventSeq = 0
const listeners = new Set<() => void>()
const runnableListeners = new Set<() => void>()

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

function getSnapshot(): WslReadiness | null {
  return readiness
}

/** True whenever the WSL2 engine is ready to serve commands (`ready` or `remote_only`). */
export function isWinEngineRunnable(state: WslReadiness | null): boolean {
  return state !== null && canUseRemoteServers(state)
}

/** Fires whenever Windows engine readiness transitions into a runnable state
 *  (`ready` or `remote_only`) from a non-runnable/unknown/checking state. */
export function onWinEngineBecameRunnable(listener: () => void): () => void {
  runnableListeners.add(listener)
  return () => { runnableListeners.delete(listener) }
}

export function publishWinEngineReadiness(next: WslReadiness): void {
  const wasRunnable = isWinEngineRunnable(readiness)
  readiness = next
  if (!wasRunnable && isWinEngineRunnable(next)) {
    for (const cb of runnableListeners) cb()
  }
  for (const listener of listeners) listener()
}

/** Publishes an authoritative push event from `win-engine-status` and bumps `eventSeq`. */
export function publishWinEngineEvent(next: WslReadiness): void {
  eventSeq += 1
  publishWinEngineReadiness(next)
}

export function getWinEngineEventSeq(): number {
  return eventSeq
}

/** Publishes a request/reply readiness result ONLY if no newer push event arrived since `sinceEventSeq`. */
export function publishWinEngineReadinessIfUnchanged(next: WslReadiness, sinceEventSeq: number): void {
  if (eventSeq === sinceEventSeq) publishWinEngineReadiness(next)
}

export function getWinEngineReadiness(): WslReadiness | null {
  return readiness
}

export function useWinEngineReadiness(): WslReadiness | null {
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot)
}

/** True on Windows desktop ONLY when readiness is confirmed non-ready (e.g.
 *  Windows 10, ARM64, BIOS virt off, AMD VBS conflict, WSL missing/error).
 *  Returns false during startup (`null` / `checking`), when `ready`, or off
 *  Windows so `NewProfileDialog` never permanently flips `'here'` to `'server'`
 *  while a healthy Win11 host is still probing. */
export function isLocalProfilesUnavailable(
  state: WslReadiness | null,
  onWindows = isWindowsDesktop(),
): boolean {
  if (!onWindows) return false
  return state !== null
    && state.state !== 'ready'
    && state.state !== 'checking'
    && state.state !== 'not_applicable'
}

/** True on Windows desktop ONLY when readiness is confirmed non-ready AND
 *  cannot even manage remote servers (e.g. WSL missing/outdated, pending
 *  reboot, engine not imported, locked, insecure interop, or engine error).
 *  Returns false for `ready`, `remote_only`, startup (`null` / `checking`),
 *  or off Windows. */
export function isRemoteServersUnavailable(
  state: WslReadiness | null,
  onWindows = isWindowsDesktop(),
): boolean {
  if (!onWindows) return false
  return state !== null
    && state.state !== 'checking'
    && state.state !== 'not_applicable'
    && !canUseRemoteServers(state)
}

/** True on Windows desktop while readiness is still unknown (`null` / `checking`)
 *  OR confirmed locally unavailable, so `ImageGate` never flashes during startup
 *  or on remote-only hosts. Always false off Windows. */
export function shouldSuppressLocalImageGate(
  state: WslReadiness | null,
  onWindows = isWindowsDesktop(),
): boolean {
  if (!onWindows) return false
  return state === null || state.state === 'checking' || isLocalProfilesUnavailable(state, true)
}

export function useLocalProfilesUnavailable(): boolean {
  return isLocalProfilesUnavailable(useWinEngineReadiness())
}

export function useRemoteServersUnavailable(): boolean {
  return isRemoteServersUnavailable(useWinEngineReadiness())
}

export function useSuppressLocalImageGate(): boolean {
  return shouldSuppressLocalImageGate(useWinEngineReadiness())
}

/** Test-only helper to reset store state between unit tests. */
export function resetWinEngineStoreForTests(): void {
  readiness = null
  eventSeq = 0
  for (const listener of listeners) listener()
}
