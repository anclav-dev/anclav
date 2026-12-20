/* A profile's terminals as the core hands them, and what the page asks of it (apps/desktop/src:
   `terminal.rs`, `terminal_window.rs`; crates/store-fs `terminal_settings.rs`). */

/** What a terminal receives, in order: output (the shell's raw bytes), the
 *  shell moving to its own window, its end. */
export type TerminalEvent = { kind: 'output'; data: Uint8Array } | { kind: 'away' } | { kind: 'exit'; code: number | null }

/** The terminal's settings (Settings → Terminal, `settings.json`). */
export type TerminalSettings = {
  /** An installed family; null: the app's own. */
  fontFamily: string | null
  fontSize: number
  /** Percent of the font's height. */
  lineHeight: number
  /** Pixels. */
  letterSpacing: number
  fontWeight: number
  boldWeight: number
  cursorStyle: 'block' | 'bar' | 'underline'
  cursorBlink: boolean
  theme: 'anclav' | 'graphite' | 'tokyo-night' | 'nord' | 'gruvbox-dark'
  scrollback: number
  copyOnSelect: boolean
  optionAsMeta: boolean
  rightClick: 'menu' | 'paste' | 'copy-or-paste'
  bell: 'none' | 'visual'
  confirmClose: boolean
  openIn: 'page' | 'window'
  /** A new shell opens with the mark and a few facts of the profile. */
  greeting: boolean
}

/** A profile's shell as a window gets it: shown here, or in its own window. */
export type TerminalOpened = { handle: TerminalHandle; away: boolean }

/** A shell in a machine, as the core runs it: send keys, follow the size, end it. */
export type TerminalHandle = {
  write: (data: string) => Promise<void>
  /** The page drew this much of the shell's output: the core reads on. */
  drawn: (bytes: number) => Promise<void>
  resize: (cols: number, rows: number) => Promise<void>
  close: () => Promise<void>
}

/** What the page asks of the core about the profiles' terminals. */
export type TerminalApi = {
  sshCommand(id: string): Promise<string>
  openInTerminal(id: string): Promise<void>
  /** The profile's shell in `slot` (none: its first) shown here: the one that runs (its
   *  recent output first) or a new one; the main window leaves one its terminal window shows. */
  openTerminal(id: string, cols: number, rows: number, onEvent: (e: TerminalEvent) => void, slot?: number): Promise<TerminalOpened>
  /** Types into the profile's shell wherever it is shown, or into the next one. */
  terminalType(id: string, text: string): Promise<void>
  /** Gives the core the greeting for the profile's next new shell: drawn on its
   *  screen before the shell's output, never sent to the machine. */
  terminalGreeting(id: string, text: string, slot?: number): Promise<void>
  /** Opens the profile's terminal window (it takes the shell over), or raises it. */
  terminalWindowShow(id: string): Promise<void>
  /** Closes it: the shell comes back to the page, or ends when `end` is true. */
  terminalWindowClose(id: string, end?: boolean): Promise<void>
  /** A terminal window's own profile. */
  terminalProfile(): Promise<{ id: string; name: string }>
  terminalSettings(): Promise<TerminalSettings>
  setTerminalSettings(settings: TerminalSettings): Promise<TerminalSettings>
  /** Monospaced font families installed on this computer. */
  terminalFonts(): Promise<string[]>
  onTerminalSettings(listener: (settings: TerminalSettings) => void): () => void
  /** A profile's shell moved into its own window (`away`) or out of it. */
  onTerminalMoved(listener: (moved: { id: string; away: boolean }) => void): () => void
  /** A shell ended, wherever it was shown: its terminal's name (`terminalKey`). */
  onTerminalEnded(listener: (id: string) => void): () => void
}
