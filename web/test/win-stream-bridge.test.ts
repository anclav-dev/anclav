/* Unit tests for the Windows streaming event bridge (`win-stream-bridge.ts`)
   that demultiplexes `win-transfer-event` and `win-process-event` payloads. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import type { ProcessEvent, TransferEvent } from '../src/shared/api-types.ts'
import {
  WIN_PROCESS_EVENT,
  WIN_TRANSFER_EVENT,
  winTransferCall,
  winWatchProcesses,
  type WinProcessEventPayload,
  type WinTransferEventPayload,
} from '../src/shared/win-stream-bridge.ts'

function createEventBus() {
  const listeners = new Map<string, Set<(payload: unknown) => void>>()
  return {
    subscribe<T>(event: string, listener: (payload: T) => void): () => void {
      let set = listeners.get(event)
      if (!set) {
        set = new Set()
        listeners.set(event, set)
      }
      const wrapped = (payload: unknown) => listener(payload as T)
      set.add(wrapped)
      return () => { set.delete(wrapped) }
    },
    emit(event: string, payload: unknown) {
      for (const listener of listeners.get(event) ?? []) listener(payload)
    },
    count(event: string): number {
      return listeners.get(event)?.size ?? 0
    },
  }
}

function fakeCall(
  fn: (command: string, args?: Record<string, unknown>) => Promise<unknown>,
): <T>(command: string, args?: Record<string, unknown>) => Promise<T> {
  return <T>(command: string, args?: Record<string, unknown>) => fn(command, args) as Promise<T>
}

describe('win-stream-bridge', () => {
  it('forwards matching win-transfer-event updates and unsubscribes in finally', async () => {
    const bus = createEventBus()
    const seen: TransferEvent[] = []
    const calls: { command: string; args?: Record<string, unknown> }[] = []

    const result = await winTransferCall(
      fakeCall(async (command, args) => {
        calls.push({ command, args })
        assert.equal(bus.count(WIN_TRANSFER_EVENT), 1, 'must subscribe before invoking command')
        bus.emit(WIN_TRANSFER_EVENT, { transfer: 'other', event: { done: 99, total: 100 } } satisfies WinTransferEventPayload)
        bus.emit(WIN_TRANSFER_EVENT, { transfer: 'tx-1', event: { done: 50, total: 100 } } satisfies WinTransferEventPayload)
        bus.emit(WIN_TRANSFER_EVENT, { transfer: 'tx-1', event: { done: 100, total: 100 } } satisfies WinTransferEventPayload)
        return true
      }),
      bus.subscribe,
      'files_download',
      { id: 'p1', path: '/tmp/a', folder: false, title: 'Save' },
      'tx-1',
      e => seen.push(e),
    )

    assert.equal(result, true)
    assert.equal(bus.count(WIN_TRANSFER_EVENT), 0)
    assert.equal(calls[0]?.command, 'files_download')
    assert.equal(calls[0]?.args?.transfer, 'tx-1')
    assert.equal(calls[0]?.args?.events, '__CHANNEL__:0')
    assert.deepEqual(seen, [{ done: 50, total: 100 }, { done: 100, total: 100 }])
  })

  it('unsubscribes transfer listener when the command rejects', async () => {
    const bus = createEventBus()
    await assert.rejects(
      () => winTransferCall(
        async () => { throw new Error('disk full') },
        bus.subscribe,
        'files_upload',
        { id: 'p1', folder: '/tmp', token: 't', overwrite: false },
        'tx-2',
        () => {},
      ),
      /disk full/,
    )
    assert.equal(bus.count(WIN_TRANSFER_EVENT), 0)
  })

  it('buffers pre-resolve process events, replays matching watch id, and unwatches on close', async () => {
    const bus = createEventBus()
    const seen: ProcessEvent[] = []
    const unwatched: number[] = []

    const handle = await winWatchProcesses(
      fakeCall(async (command, args) => {
        if (command === 'processes_watch') {
          assert.equal(bus.count(WIN_PROCESS_EVENT), 1, 'must subscribe before invoking processes_watch')
          // Events arriving before watch id resolves: wrong watch, wrong profile, and matching watch.
          bus.emit(WIN_PROCESS_EVENT, { watch: 99, profile: 'p1', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
          bus.emit(WIN_PROCESS_EVENT, { watch: 7, profile: 'p2', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
          bus.emit(WIN_PROCESS_EVENT, { watch: 7, profile: 'p1', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
          return 7
        }
        if (command === 'processes_unwatch') {
          unwatched.push(Number(args?.watch))
          return undefined
        }
        throw new Error(`unexpected command: ${command}`)
      }),
      bus.subscribe,
      'p1',
      ['cpu'],
      e => seen.push(e),
    )

    assert.equal(seen.length, 1)
    assert.deepEqual(seen[0], { kind: 'ended' })

    bus.emit(WIN_PROCESS_EVENT, { watch: 8, profile: 'p1', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
    assert.equal(seen.length, 1)
    bus.emit(WIN_PROCESS_EVENT, { watch: 7, profile: 'p1', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
    assert.equal(seen.length, 2)

    await handle.close()
    assert.equal(bus.count(WIN_PROCESS_EVENT), 0)
    assert.deepEqual(unwatched, [7])

    bus.emit(WIN_PROCESS_EVENT, { watch: 7, profile: 'p1', event: { kind: 'ended' } } satisfies WinProcessEventPayload)
    assert.equal(seen.length, 2)
  })

  it('cleans up process event subscription when processes_watch rejects', async () => {
    const bus = createEventBus()
    await assert.rejects(
      () => winWatchProcesses(
        async () => { throw new Error('not running') },
        bus.subscribe,
        'p1',
        [],
        () => {},
      ),
      /not running/,
    )
    assert.equal(bus.count(WIN_PROCESS_EVENT), 0)
  })
})
