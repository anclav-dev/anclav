/* Idempotent Windows WSL2 readiness subscription shared by StartGate and
   WinEngineBanner so readiness events flow immediately on Windows startup. */
import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect } from 'react'

import { api } from '~/shared/api'
import { isWindowsDesktop, type WslReadiness } from '~/shared/win-bridge'
import { publishWinEngineEvent, publishWinEngineReadiness } from '~/shared/win-engine-store'

const WIN_ENGINE_STATUS_EVENT = 'win-engine-status'

let consumers = 0
let syncGen = 0
let unlisten: (() => void) | null = null

function hasTauriEventRuntime(): boolean {
  if (!isTauri() || typeof window === 'undefined') return false
  const internals = (
    window as { __TAURI_INTERNALS__?: { invoke?: unknown; transformCallback?: unknown } }
  ).__TAURI_INTERNALS__
  return typeof internals?.invoke === 'function' && typeof internals?.transformCallback === 'function'
}

function callUnlisten(fn: (() => void) | null): void {
  if (!fn) return
  try {
    const result: unknown = fn()
    if (result instanceof Promise) void result.catch(() => {})
  } catch {
    // Ignore listener teardown errors during unmount/shutdown.
  }
}

function fetchInitialStatus(gen: number, hasReceivedEvent: () => boolean): void {
  void api.winEngineStatus().then(readiness => {
    if (gen === syncGen && consumers > 0 && !hasReceivedEvent()) {
      publishWinEngineReadiness(readiness)
    }
  }).catch(() => {})
}

async function startTauriSync(
  gen: number,
  onEvent: (readiness: WslReadiness) => void,
  hasReceivedEvent: () => boolean,
): Promise<void> {
  let stop: () => void
  try {
    stop = await listen<WslReadiness>(WIN_ENGINE_STATUS_EVENT, event => {
      onEvent(event.payload)
    })
  } catch {
    if (gen === syncGen && consumers > 0) fetchInitialStatus(gen, hasReceivedEvent)
    return
  }
  if (gen !== syncGen || consumers <= 0) {
    callUnlisten(stop)
    return
  }
  unlisten = stop
  fetchInitialStatus(gen, hasReceivedEvent)
}

export function useWinEngineSync(): void {
  useEffect(() => {
    if (!isWindowsDesktop()) return
    consumers += 1
    if (consumers === 1) {
      const gen = ++syncGen
      let receivedEvent = false
      const onEvent = (readiness: WslReadiness) => {
        if (gen !== syncGen || consumers <= 0) return
        receivedEvent = true
        publishWinEngineEvent(readiness)
      }
      if (hasTauriEventRuntime()) {
        void startTauriSync(gen, onEvent, () => receivedEvent)
      } else {
        unlisten = api.onWinEngineStatus(onEvent)
        fetchInitialStatus(gen, () => receivedEvent)
      }
    }
    return () => {
      consumers -= 1
      if (consumers === 0) {
        syncGen += 1
        const stop = unlisten
        unlisten = null
        callUnlisten(stop)
      }
    }
  }, [])
}
