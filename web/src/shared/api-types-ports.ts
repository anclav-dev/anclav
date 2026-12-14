/* One-way port bridge shapes (`apps/desktop/src/ports.rs`; ADR 0023). */

export type PortView = {
  guestPort: number
  process: string
  /** Loopback port bound on this computer (`127.0.0.1:<hostPort>`), when active. */
  hostPort?: number
  /** Auto-forward whenever this port starts listening inside the machine. */
  pinned: boolean
  /** True when a server is currently listening on `guestPort` inside the machine. */
  listening: boolean
}

export type PortsChanged = {
  id: string
  ports: PortView[]
}

export type PortsApi = {
  /** Opens a one-way `127.0.0.1` bridge to `guestPort`; returns the bound host port. */
  portOpen(id: string, guestPort: number): Promise<number>
  /** Ensures `guestPort` is bridged and opens `http://127.0.0.1:<hostPort>` on this computer. */
  openForwardedPort(id: string, guestPort: number): Promise<number>
  /** Closes an active `127.0.0.1` bridge for `guestPort`. */
  portClose(id: string, guestPort: number): Promise<void>
  /** Pins or unpins `guestPort` on a local profile; returns the updated list. */
  setPortPinned(id: string, guestPort: number, pinned: boolean): Promise<PortView[]>
  /** Live updates whenever listening, forwarded, or pinned ports change. */
  onPorts(listener: (change: PortsChanged) => void): () => void
}
