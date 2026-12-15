/* What the settings' terminal preview shows: a few lines a shell paints, with
   the ANSI colours (normal, bright, grey), bold and dim text, and the cursor
   after a prompt. Loads no xterm. */
import type { TerminalSettings } from '~/shared/api'

import { greeting, MARK_ROWS, type GreetingFacts } from './greeting'
import { themeColours } from './themes'

const PROMPT = '\u001b[1;32madmin@debian-4f1c\u001b[0m:\u001b[1;34m~/project\u001b[0m$ '

const LINES = [
  `${PROMPT}ls -F`,
  '\u001b[34msrc/\u001b[0m  \u001b[32mbuild.sh*\u001b[0m  \u001b[31mdump.tar.gz\u001b[0m  \u001b[36mlink@\u001b[0m  \u001b[33mnotes.txt\u001b[0m  \u001b[35mlogo.png\u001b[0m',
  '\u001b[94mdocs/\u001b[0m  \u001b[92mdeploy.sh*\u001b[0m  \u001b[91merror.log\u001b[0m  \u001b[96mmirror@\u001b[0m  \u001b[93mtodo.txt\u001b[0m  \u001b[95ma.png\u001b[0m  \u001b[90m.env\u001b[0m',
  '\u001b[1mbold text\u001b[0m  \u001b[2mdim text\u001b[0m  plain text',
  `${PROMPT}git status -sb`,
  '\u001b[1;32m##\u001b[0m \u001b[32mmain\u001b[0m...\u001b[31morigin/main\u001b[0m [ahead 1]',
  '\u001b[32mM\u001b[0m  src/lib.rs   \u001b[31m M\u001b[0m README.md   \u001b[31m??\u001b[0m notes.txt',
  PROMPT,
]

/** What a profile says of itself in the preview's greeting. */
const GREETING_FACTS: GreetingFacts = {
  profile: 'Work',
  device: 'admin@debian-4f1c',
  hardware: 'Neoverse-N1 · 4 cores · 4 GB',
  exit: 'SOCKS5 proxy · 203.0.•.• · Japan',
  harnesses: ['Claude Code', 'Codex CLI'],
  commands: ['claude', 'codex'],
  uptime: '2 h 5 min',
}

/** The lines kept under the greeting: the palette, the weights, the prompt. */
const AFTER_GREETING = [LINES[1], LINES[2], LINES[3], PROMPT]
/** The greeting's rows: the mark, and the empty line after it. */
const GREETING_ROWS = MARK_ROWS + 1

/** The sample, as the shell would write it; the last line has no end, the
 *  cursor stands there. With the greeting on, it opens the screen. */
export function previewSample(s: TerminalSettings): string {
  if (!s.greeting) return LINES.join('\r\n')
  return greeting(GREETING_FACTS, PREVIEW_COLS, themeColours(s.theme)) + AFTER_GREETING.join('\r\n')
}

export function previewRows(s: TerminalSettings): number {
  return s.greeting ? GREETING_ROWS + AFTER_GREETING.length : LINES.length
}
/** Wide enough for the longest line (the sample's lines are at most 62 columns,
 *  so none wraps and every row is one row); a narrow page clips what does not fit. */
export const PREVIEW_COLS = 64

/** The screen's height with these settings before it is drawn (it keeps the page
 *  from jumping while xterm loads): the rows at the line a letter takes. The
 *  screen sets its own height once it is there, its rows at the cells' real one. */
export function previewHeight(s: TerminalSettings): string {
  return `${previewRows(s) * Math.ceil((s.fontSize * s.lineHeight) / 100)}px`
}
