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
  /* The further numbers (`process-columns.ts`); `null`: not read for it
     (another view is shown, the machine is older, or it may not be looked
     into). */
  /** Processor time since it started, milliseconds. */
  cpuTime: number | null
  threads: number | null
  /** Times a second its threads went to sleep and woke up. */
  wakeups: number | null
  openFiles: number | null
  diskRead: number | null
  diskWritten: number | null
  /** TCP bytes and packets. */
  netSent: number | null
  netReceived: number | null
  packetsOut: number | null
  packetsIn: number | null
}

/** A view whose costlier numbers are read only while it is shown. */
export type ProcessDetail = 'cpu' | 'memory' | 'disk' | 'network'

/** Which further numbers a sample carries. */
export type ProcessReads = {
  /** CPU time and threads: a machine that reads further numbers at all. */
  times: boolean
  /** The views whose costlier numbers were read. */
  details: ProcessDetail[]
  /** The kernel keeps no per-connection counters (a Direct VPS on an old kernel). */
  networkUnsupported: boolean
}

export type ProcessSample = {
  /** The whole machine, thousandths of one core (at most `cores` × 1000). */
  cpu: number
  cores: number
  memoryUsed: number
  memoryTotal: number
  processes: ProcessRow[]
  reads: ProcessReads
}

/** A watch's news: a sample about once a second, or that it ended (the
 *  machine stopped). */
export type ProcessEvent = { kind: 'sample'; sample: ProcessSample } | { kind: 'ended' }

/** A process window's own profile: the parts of its summary the window
 *  uses (the core sends the whole `ProfileSummary`). */
export type ProcessWindowProfile = {
  id: string
  name: string
  /** `running` while its machine runs. */
  state: string
  /** `direct_host` for a Direct VPS profile. */
  runtimeMode?: string
  /** What its machine has (`Hardware`). */
  hardware?: { cpu: string; cores: number; memoryMib: number }
}

/** What became of an ask to end a process. */
export type Signalled = 'sent' | 'gone' | 'protected' | 'failed'

/** The menu bar window (apps/desktop/src/tray.rs) and its setting. */
export type TrayApi = {
  /** The window takes the page's height and shows. */
  trayFit(height: number): Promise<void>
  /** Esc: the window closes as a click elsewhere closes it. */
  trayClose(): Promise<void>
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
  /** Watches the running machine's processes until `close`, with the
   *  costlier numbers of `details` (the views shown): the machine reads them
   *  only while some watch is open. */
  watchProcesses(id: string, details: ProcessDetail[], onEvent: (e: ProcessEvent) => void): Promise<{ close(): Promise<void> }>
  /** Asks process `pid` (the one that `started` then) to end; `force`: at once. */
  signalProcess(id: string, pid: number, started: number, force: boolean): Promise<Signalled>
  /** Opens the profile's process monitor in its own window, or brings it forward. */
  processWindowShow(id: string): Promise<void>
  /** In a process window: its own profile, as the sidebar lists it. */
  processWindowProfile(): Promise<ProcessWindowProfile>
  /** In a process window: closes it (nothing in the machine stops). */
  processWindowClose(): Promise<void>
}
