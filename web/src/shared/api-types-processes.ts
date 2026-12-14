/* What runs in a profile's machine as the core shows it
   (apps/desktop/src/processes.rs); part of `api-types.ts`. Names come from
   the machine: shown with `VisibleText`, never trusted. CPU is counted in
   thousandths of one core (1000: one core busy all the time). */

/** The profile's user's; the system's (can be ended, with care); one that
 *  keeps the machine running and is never ended from here. */
export type ProcessKind = 'user' | 'system' | 'protected'

export type ProcessRow = {
  pid: number
  /** With the pid, which process this is (a pid is used again). */
  started: number
  name: string
  /** Its command line after the program. */
  args: string
  user: string
  /** Thousandths of one core since the sample before. */
  cpu: number
  /** Resident memory, bytes. */
  memory: number
  /** Seconds since it started. */
  up: number
  kind: ProcessKind
}

export type ProcessSample = {
  /** The whole machine, thousandths of one core (at most `cores` × 1000). */
  cpu: number
  cores: number
  memoryUsed: number
  memoryTotal: number
  processes: ProcessRow[]
}

/** A watch's news: a sample about once a second, or that it ended (the
 *  machine stopped). */
export type ProcessEvent = { kind: 'sample'; sample: ProcessSample } | { kind: 'ended' }

/** What became of an ask to end a process. */
export type Signalled = 'sent' | 'gone' | 'protected' | 'failed'

/** The menu bar window (apps/desktop/src/tray.rs) and its setting. */
export type TrayApi = {
  /** The window takes the page's height and shows. */
  trayFit(height: number): Promise<void>
  trayOpenMain(): Promise<void>
  trayOpenSettings(): Promise<void>
  trayOpenProfile(id: string): Promise<void>
  trayQuit(stopMachines?: boolean): Promise<void>
  /** The main window: the menu bar window picked a profile. */
  onOpenProfile(listener: (id: string) => void): () => void
  /** The main window: the menu bar window picked Settings. */
  onOpenSettings(listener: () => void): () => void
}

export type ProcessesApi = TrayApi & {
  /** Watches the running machine's processes until `close`: the machine
   *  reads them only while some watch is open. */
  watchProcesses(id: string, onEvent: (e: ProcessEvent) => void): Promise<{ close(): Promise<void> }>
  /** Asks process `pid` (the one that `started` then) to end; `force`: at once. */
  signalProcess(id: string, pid: number, started: number, force: boolean): Promise<Signalled>
}
