/* The greeting a new shell opens with: the Tall Monolith mark rendered with
   pure ANSI background-color cells (no Unicode block glyphs, so macOS
   Terminal.app, iTerm2, Ghostty and xterm.js draw solid seamless edges without
   inter-row stripes) and a few facts of the profile, drawn into the terminal's
   own screen before the shell's first output (the core keeps it with the
   shell's past, `terminal_open`). Nothing of it is sent into the machine: it
   is host-side text only. Pure: the facts come in already worded
   (`greeting-facts.ts` makes them), the colours from the terminal's theme.
   Beside the mark when there is room, else the compact `anclav` label with
   the facts below it. All of its text is English, whatever the interface
   language: it is the machine's own screen, and the facts come in worded in
   English too (`greeting-facts.ts`). */
import type { TerminalColours } from './themes'

export type GreetingFacts = {
  profile: string
  /** «user@host». */
  device?: string
  /** «Neoverse-N1 · 4 cores · 4 GB». */
  hardware?: string
  /** «SOCKS5 proxy · 203.0.113.5 · Germany». */
  exit?: string
  /** The installed harnesses' names. */
  harnesses?: readonly string[]
  /** Runnable CLI commands for installed harnesses (e.g. `['claude', 'codex']`). */
  commands?: readonly string[]
  /** «2 h 5 min». */
  uptime?: string
}

/** Below this many columns the mark is one line and the facts go under it. */
export const NARROW_BELOW = 60

type MarkRun = { width: number; tone: 'frame' | 'empty' | 'cut' }

/** Tall Monolith (16 cols × 8 rows, matching `wordmark.tsx` viewBox 0 0 32 32):
 *  4-col side walls, 2-row top/bottom walls (uniform thickness at ~1:2 cell
 *  aspect), 8×4 hollow center, and a centered 4×2 flush orange square on the
 *  right wall. Pure background-colored spaces eliminate inter-row gaps. */
const MARK: readonly (readonly MarkRun[])[] = [
  [{ width: 16, tone: 'frame' }],
  [{ width: 16, tone: 'frame' }],
  [{ width: 4, tone: 'frame' }, { width: 8, tone: 'empty' }, { width: 4, tone: 'frame' }],
  [{ width: 4, tone: 'frame' }, { width: 8, tone: 'empty' }, { width: 4, tone: 'cut' }],
  [{ width: 4, tone: 'frame' }, { width: 8, tone: 'empty' }, { width: 4, tone: 'cut' }],
  [{ width: 4, tone: 'frame' }, { width: 8, tone: 'empty' }, { width: 4, tone: 'frame' }],
  [{ width: 16, tone: 'frame' }],
  [{ width: 16, tone: 'frame' }],
]
/** Number of rows drawn by the wide-layout monolith mark. */
export const MARK_ROWS = MARK.length

const WORDMARK = 'anclav'
const MARK_WIDTH = 16
const GAP = 4
const LABEL_GAP = 2
const ELLIPSIS = '…'
const HINT_PREFIX = '  ·  run '
const MIN_HINT_ROOM = HINT_PREFIX.length + 2

/** A fact's parts, as `greeting-facts.ts` joins them. */
const PART_SEPARATOR = ' · '

const RESET = '\u001b[0m'
const DIM = '\u001b[2m'
const BOLD = '\u001b[1m'
const isControl = (c: string) => {
  const code = c.codePointAt(0) ?? 0
  return code < 0x20 || (code >= 0x7f && code <= 0x9f)
}

type Rgb = readonly [number, number, number]

function rgb(hex: string): Rgb | null {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(hex)
  return m ? [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)] : null
}

const fg = (c: Rgb | null) => (c ? `\u001b[38;2;${c.join(';')}m` : '')
const bg = (c: Rgb | null) => (c ? `\u001b[48;2;${c.join(';')}m` : '')

/** The truecolour sequence of a colour between the accent's top and bottom
 *  (`at` 0..1); none when the theme gave no readable colour. */
function accentAt(accent: TerminalColours['accent'], at: number): string {
  const [top, bottom] = [rgb(accent[0]), rgb(accent[1])]
  if (!top || !bottom) return ''
  const mix = top.map((c, i) => Math.round(c + (bottom[i] - c) * at))
  return `\u001b[38;2;${mix.join(';')}m`
}

/** A fact's text as one line of plain characters: no control characters (a
 *  name from the machine must not move the cursor), cut with «…» to `max`. */
function line(text: string, max: number): string {
  const chars = Array.from(text).filter(c => !isControl(c))
  if (chars.length <= max) return chars.join('')
  return chars.slice(0, Math.max(0, max - 1)).join('') + ELLIPSIS
}

function sanitizeCommands(commands?: readonly string[]): string[] {
  return (commands ?? [])
    .map(cmd => Array.from(cmd).filter(c => !isControl(c)).join('').trim())
    .filter(Boolean)
}

type Row = { label: string; value: string }

function rows(facts: GreetingFacts): Row[] {
  const all: [string, string | undefined][] = [
    ['Profile', facts.profile],
    ['Device', facts.device],
    ['Hardware', facts.hardware],
    ['Exit', facts.exit],
    ['Agents', facts.harnesses?.length ? facts.harnesses.join(', ') : undefined],
    ['Uptime', facts.uptime],
  ]
  return all.flatMap(([label, value]) => (value ? [{ label, value }] : []))
}

function drawMarkRow(runs: readonly MarkRun[], frame: Rgb | null, cut: Rgb | null): string {
  const fill = (colour: Rgb | null, width: number) =>
    colour ? `${bg(colour)}${' '.repeat(width)}${RESET}` : '█'.repeat(width)
  return runs.map(run => {
    switch (run.tone) {
      case 'frame': return fill(frame, run.width)
      case 'cut': return fill(cut, run.width)
      case 'empty': return ' '.repeat(run.width)
    }
  }).join('')
}

function wordmarkLine(wordmark: string, commands: readonly string[], room: number): string {
  if (!commands.length) return wordmark
  const hintRoom = room - WORDMARK.length
  if (hintRoom < MIN_HINT_ROOM) return wordmark
  return `${wordmark}${DIM}${line(`${HINT_PREFIX}${commands.join(PART_SEPARATOR)}`, hintRoom)}${RESET}`
}

/** The greeting for a screen `columns` wide, with ANSI colours; every line ends
 *  with CR LF, and one empty line follows the last. */
export function greeting(facts: GreetingFacts, columns: number, theme: TerminalColours): string {
  const facing = rows(facts)
  const commands = sanitizeCommands(facts.commands)
  const labelWidth = Math.max(0, ...facing.map(r => Array.from(r.label).length)) + LABEL_GAP
  const frame = rgb(theme.mark?.[0] ?? theme.foreground)
  const cut = rgb(theme.mark?.[1] ?? theme.accent[1])
  const accent = (at: number) => accentAt(theme.accent, at)
  // Labels in the middle of the accent (dim when the theme has none), the
  // profile's name bold, the parts of a value (« · ») dim.
  const labelStyle = accent(0.5) || DIM
  const wordmark = `${fg(frame)}${BOLD}${WORDMARK}${RESET}`
  const fact = (r: Row, room: number) => {
    const value = line(r.value, Math.max(1, room - labelWidth))
    const body = value.replaceAll(PART_SEPARATOR, `${DIM}${PART_SEPARATOR}${RESET}`)
    return `${labelStyle}${r.label.padEnd(labelWidth)}${RESET}${r.label === 'Profile' ? BOLD : ''}${body}${RESET}`
  }

  if (columns < NARROW_BELOW) {
    const narrowRoom = Math.max(1, columns - 1)
    const out = [wordmark, ...facing.map(r => fact(r, narrowRoom))]
    if (commands.length) out.push(`${DIM}${line(`run ${commands.join(PART_SEPARATOR)}`, narrowRoom)}${RESET}`)
    return out.join('\r\n') + '\r\n\r\n'
  }
  // Six facts from the top, breathing row, then the lowercase `anclav` wordmark
  // (plus installed agent quick-run hint) flush with the monolith's last row.
  const last = MARK.length - 1
  const sideRoom = columns - MARK_WIDTH - GAP - 1
  const out = MARK.map((runs, i) => {
    const drawn = drawMarkRow(runs, frame, cut)
    const beside = i === last
      ? wordmarkLine(wordmark, commands, sideRoom)
      : facing[i] && fact(facing[i], sideRoom)
    return beside ? `${drawn}${' '.repeat(GAP)}${beside}` : drawn
  })
  return out.join('\r\n') + '\r\n\r\n'
}
