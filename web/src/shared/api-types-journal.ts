/* The agents' request journal of a profile (ADR 0025; mirrors of
   `apps/desktop/src/journal.rs`, `rename_all = "camelCase"`). Only redacted
   text ever comes here: the machine's process takes secrets out before it
   keeps anything. */

/** How a request went: answered whole, cut off, upgraded to a WebSocket,
 *  passed through unread, or the tool refused the machine's authority. */
export type JournalOutcome = 'done' | 'broken' | 'upgraded' | 'passed' | 'refused'

/** Why a request was not read (`note`). */
export type JournalNote = 'listed' | 'not-trusted' | 'protocol' | 'refused' | 'browser' | 'private' | 'unverified'
  | 'failed'

export type JournalRow = {
  id: number
  atMs: number
  durationMs: number
  tool: string
  provider: string
  host: string
  method: string
  path: string
  model: string | null
  input: number | null
  output: number | null
  cacheRead: number | null
  cacheWrite: number | null
  outcome: JournalOutcome
  status: number | null
  stream: boolean
  stop: string | null
  note: JournalNote | null
  sent: number
  received: number
}

export type JournalSettings = { on: boolean; keep: boolean }

export type JournalView = {
  settings: JournalSettings
  /** The exit is a WireGuard tunnel: nothing is read. */
  tunnel: boolean
  running: boolean
  /** The running machine reads its agents' requests. */
  reading: boolean
  /** Rows after the asked id, oldest first. */
  rows: JournalRow[]
}

export type JournalBody = {
  headers: [string, string][]
  /** Pretty JSON when `json`, else the body's text. */
  text: string
  json: boolean
  /** Cut where the journal stops keeping a body. */
  cut: boolean
  /** A stream's events the text was assembled from. */
  events: number | null
}

export type JournalEntry = { row: JournalRow; request: JournalBody; response: JournalBody }

export type JournalApi = {
  /** Rows newer than `after` (0: all of them). */
  journalRows(id: string, after: number): Promise<JournalView>
  journalEntry(id: string, row: number): Promise<JournalEntry | null>
  journalClear(id: string): Promise<void>
  /** From the next start of the machine on. */
  setJournal(id: string, settings: JournalSettings): Promise<void>
}
