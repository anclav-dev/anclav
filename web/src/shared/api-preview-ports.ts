/* Sample data for the one-way port bridge in preview builds (`api-preview.ts`). */
import type { PortsApi, PortsChanged, PortView } from './api-types-ports'

const state: Record<string, PortView[]> = {
  'client-a': [
    { guestPort: 5173, process: 'vite', hostPort: 5173, pinned: true, listening: true },
    { guestPort: 8000, process: 'python3', pinned: false, listening: true },
  ],
  'hetzner-direct': [
    { guestPort: 3000, process: 'node', hostPort: 3000, pinned: true, listening: true },
    { guestPort: 8080, process: 'python3', pinned: false, listening: true },
  ],
}

const listeners = new Set<(change: PortsChanged) => void>()

function emit(id: string) {
  const ports = previewPortsOf(id)
  for (const listener of listeners) listener({ id, ports })
}

export function previewPortsOf(id: string): PortView[] {
  return (state[id] ?? []).map(row => ({ ...row }))
}

export function previewPortsApi(later: <T>(value: T) => Promise<T>): PortsApi {
  return {
    async portOpen(id, guestPort) {
      const rows = state[id] ?? []
      const row = rows.find(r => r.guestPort === guestPort)
      const hostPort = row?.hostPort ?? guestPort
      if (row) {
        row.hostPort = hostPort
        emit(id)
      }
      return later(hostPort)
    },
    async openForwardedPort(id, guestPort) {
      const rows = state[id] ?? []
      const row = rows.find(r => r.guestPort === guestPort)
      const hostPort = row?.hostPort ?? guestPort
      if (row) {
        row.hostPort = hostPort
        emit(id)
      }
      return later(hostPort)
    },
    async portClose(id, guestPort) {
      const rows = state[id] ?? []
      const row = rows.find(r => r.guestPort === guestPort)
      if (row) {
        row.hostPort = undefined
        emit(id)
      }
      return later(undefined)
    },
    async setPortPinned(id, guestPort, pinned) {
      const rows = state[id] ?? (state[id] = [])
      const row = rows.find(r => r.guestPort === guestPort)
      if (row) {
        row.pinned = pinned
        if (pinned && row.hostPort === undefined && row.listening) row.hostPort = guestPort
        if (!pinned && !row.listening && row.hostPort === undefined) {
          state[id] = rows.filter(r => r.guestPort !== guestPort)
        }
      } else if (pinned) {
        rows.push({ guestPort, process: '', pinned: true, listening: false })
        rows.sort((a, b) => a.guestPort - b.guestPort)
      }
      emit(id)
      return later(previewPortsOf(id))
    },
    onPorts(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}
