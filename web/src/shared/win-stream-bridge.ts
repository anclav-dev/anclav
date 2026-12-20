/* Windows event-bridge adapters for streaming Tauri `Channel` commands
   (`files_download`, `files_upload`, `processes_watch`). On Windows, these
   commands execute inside the WSL2 headless daemon over `daemon_call`, where
   Tauri's `MockRuntime` cannot push bytes/events over a native WebView2
   `Channel`. Instead, the daemon emits forwarded Tauri events
   (`win-transfer-event`, `win-process-event`) which we demultiplex here. */
import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ProcessDetail, ProcessEvent, TransferEvent } from './api-types'

type CallFn = <T>(command: string, args?: Record<string, unknown>) => Promise<T>
export type UnlistenFn = () => void
export type SubscribeFn = <T>(
  event: string,
  listener: (payload: T) => void,
) => UnlistenFn | Promise<UnlistenFn>

export const WIN_TRANSFER_EVENT = 'win-transfer-event'
export const WIN_PROCESS_EVENT = 'win-process-event'

/** Serialized placeholder Tauri channel id consumed by WSL2 `MockRuntime`. */
const DAEMON_CHANNEL_PLACEHOLDER = '__CHANNEL__:0'
const MAX_BUFFERED_PROCESS_EVENTS = 64

export interface WinTransferEventPayload {
  transfer: string
  event: TransferEvent
}

export interface WinProcessEventPayload {
  watch: number
  profile: string
  event: ProcessEvent
}

function hasTauriEventRuntime(): boolean {
  if (!isTauri() || typeof window === 'undefined') return false
  const internals = (
    window as { __TAURI_INTERNALS__?: { invoke?: unknown; transformCallback?: unknown } }
  ).__TAURI_INTERNALS__
  return typeof internals?.invoke === 'function' && typeof internals?.transformCallback === 'function'
}

/** Registers the event listener and awaits its Tauri `listen()` promise (or an
 *  async `subscribe` hook) so the backend listener is active before the
 *  streaming RPC command is invoked. */
async function awaitSubscription<T>(
  subscribe: SubscribeFn,
  event: string,
  listener: (payload: T) => void,
): Promise<UnlistenFn> {
  if (hasTauriEventRuntime()) {
    return listen<T>(event, e => listener(e.payload))
  }
  return subscribe<T>(event, listener)
}

export async function winTransferCall(
  call: CallFn,
  subscribe: SubscribeFn,
  command: 'files_download' | 'files_upload',
  args: Record<string, unknown>,
  transfer: string,
  onProgress: (e: TransferEvent) => void,
): Promise<boolean> {
  let active = true
  const unlisten = await awaitSubscription<WinTransferEventPayload>(
    subscribe,
    WIN_TRANSFER_EVENT,
    payload => {
      if (active && payload.transfer === transfer) onProgress(payload.event)
    },
  )
  try {
    return await call<boolean>(command, { ...args, transfer, events: DAEMON_CHANNEL_PLACEHOLDER })
  } finally {
    if (active) {
      active = false
      unlisten()
    }
  }
}

export async function winWatchProcesses(
  call: CallFn,
  subscribe: SubscribeFn,
  id: string,
  details: ProcessDetail[],
  onEvent: (e: ProcessEvent) => void,
): Promise<{ close(): Promise<void> }> {
  let closed = false
  let resolvedWatch: number | null = null
  const buffered: WinProcessEventPayload[] = []

  const unlisten = await awaitSubscription<WinProcessEventPayload>(
    subscribe,
    WIN_PROCESS_EVENT,
    payload => {
      if (closed) return
      if (resolvedWatch === null) {
        if (payload.profile === id) {
          if (buffered.length >= MAX_BUFFERED_PROCESS_EVENTS) buffered.shift()
          buffered.push(payload)
        }
        return
      }
      if (payload.watch === resolvedWatch) onEvent(payload.event)
    },
  )

  const stopListening = () => {
    if (closed) return
    closed = true
    buffered.length = 0
    unlisten()
  }

  let watch: number
  try {
    watch = await call<number>('processes_watch', { id, details, events: DAEMON_CHANNEL_PLACEHOLDER })
  } catch (err) {
    stopListening()
    throw err
  }

  resolvedWatch = watch
  const pending = buffered.splice(0, buffered.length)
  try {
    for (const item of pending) {
      if (closed) break
      if (item.watch === watch) onEvent(item.event)
    }
  } catch (err) {
    stopListening()
    void call<void>('processes_unwatch', { watch }).catch(() => {})
    throw err
  }

  return {
    close: () => {
      stopListening()
      return call<void>('processes_unwatch', { watch })
    },
  }
}
