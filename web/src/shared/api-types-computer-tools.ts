/* Types for the computer's tools a profile's machine may use (ADR 0038):
   what the computer has, grouped into sets; what each profile has enabled and
   how each run is allowed; the person's answers to the machine's asks; the
   runs. Mirrors `apps/desktop/src/computer_tools.rs`. */

/** A program the machine can run; a library folder, an SDK or a version
 *  manager's folder the cage reads (never copied into the machine). */
export type ToolKind = 'program' | 'library' | 'sdk' | 'manager'

/** How a run of a program is allowed: ask every time, for this session (until
 *  the machine stops) or always. */
export type ToolGrant = 'ask' | 'session' | 'always'

/** The known sets (their names come from the app), `custom` for the person's own. */
export type ToolSetId =
  | 'apple' | 'rust' | 'python' | 'node' | 'go' | 'java' | 'blender' | 'common' | 'custom'

export type ComputerTool = {
  /** Stable id (`<set>/<name>` for found ones). */
  id: string
  name: string
  kind: ToolKind
  version?: string
  /** Where it is on this computer (shown to the person only, never to the machine). */
  path: string
  /** Enabled for this profile. */
  enabled: boolean
  /** Only for programs. */
  grant: ToolGrant
  /** Added by the person («Add your own»): can be removed. */
  custom?: boolean
}

export type ToolSet = {
  id: ToolSetId
  tools: ComputerTool[]
}

/** What isolates a run here: macOS's sandbox, bubblewrap on Linux, or nothing
 *  (then every run is confirmed). */
export type ToolCage = 'seatbelt' | 'bubblewrap' | 'none'

export type ComputerToolsStatus = {
  cage: ToolCage
  sets: ToolSet[]
  /** When the computer was last looked through (Unix seconds). */
  scannedAt: number
}

/** A question the machine is waiting on: run a program, or enable a tool
 *  that is not enabled for the profile. */
export type ToolAsk = {
  id: string
  profileId: string
  kind: 'run' | 'enable'
  toolId: string
  toolName: string
  version?: string
  /** Run only: the project (its name in the machine) and the arguments. */
  project?: string
  args?: string[]
  /** Run only: the project's build scripts changed since the last «always». */
  changedScripts?: string[]
  /** Run only: it runs in a sandbox (offline, on a copy of the project);
   *  otherwise as the person. */
  sandboxed?: boolean
  /** The longest «yes» this ask may get besides «once»: `always` in a
   *  sandbox, `session` without one, `null` when this computer has no sandbox. */
  longest: 'always' | 'session' | null
  /** Unix seconds. */
  askedAt: number
  /** Seconds the machine still waits; then the ask counts as denied. */
  waitsFor: number
}

/** The person's answer. For an `enable` ask, `always` enables the tool for
 *  the profile. */
export type ToolAnswer = 'once' | 'session' | 'always' | 'deny'

export type ToolRunResult = 'succeeded' | 'failed' | 'denied' | 'stopped' | 'timedOut'

/** One line of the runs' journal (the machine's events, ADR 0026). */
export type ToolRun = {
  id: string
  toolName: string
  project: string
  args: string[]
  /** Unix seconds. */
  at: number
  durationMs?: number
  result: ToolRunResult
  /** How it was allowed; absent when denied. */
  allowedBy?: 'always' | 'session' | 'once'
}

/** «Add your own»: a program file, a library folder or an SDK folder. */
export type CustomToolKind = Extract<ToolKind, 'program' | 'library' | 'sdk'>

export type ComputerToolsApi = {
  computerTools(profileId: string): Promise<ComputerToolsStatus>
  /** Looks through the computer again (cheap probes only). */
  rescanComputerTools(profileId: string): Promise<ComputerToolsStatus>
  setToolEnabled(profileId: string, toolId: string, enabled: boolean): Promise<ComputerToolsStatus>
  setToolSetEnabled(profileId: string, setId: ToolSetId, enabled: boolean): Promise<ComputerToolsStatus>
  setToolGrant(profileId: string, toolId: string, grant: ToolGrant): Promise<ComputerToolsStatus>
  /** A native picker for the path; `null` when the person cancels. */
  chooseCustomToolPath(kind: CustomToolKind): Promise<string | null>
  addCustomTool(profileId: string, kind: CustomToolKind, path: string, name: string): Promise<ComputerToolsStatus>
  removeCustomTool(profileId: string, toolId: string): Promise<ComputerToolsStatus>
  toolRuns(profileId: string): Promise<ToolRun[]>
  /** Every profile's open asks, oldest first. */
  toolAsks(): Promise<ToolAsk[]>
  answerToolAsk(askId: string, answer: ToolAnswer): Promise<void>
  /** Fires with the open asks whenever they change. */
  onToolAsks(listener: (asks: ToolAsk[]) => void): () => void
}
