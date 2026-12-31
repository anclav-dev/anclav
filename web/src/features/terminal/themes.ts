/* The terminal's colour themes (Settings → Terminal): a few dark ones that sit
   well in the app. These are the colours programs in the shell paint with
   (the sixteen ANSI colours), so they are data here, the one place colour
   literals belong outside the tokens (docs/DESIGN.md §6). «Anclav» takes its
   background, text, cursor and selection from the app's `--terminal-*` tokens. */
import type { TerminalSettings } from '~/shared/api'
import { t } from '~/shared/i18n'

export type ThemeId = TerminalSettings['theme']

export type TerminalColours = {
  background: string
  foreground: string
  cursor: string
  selectionBackground: string
  ansi: readonly string[]
  /** The accent used for greeting labels: light top and darker bottom. */
  accent: readonly [string, string]
  /** The Tall Monolith greeting mark colours: frame ink (`#ededed`) and flush
   *  cut accent square (`#dd6300`). */
  mark?: readonly [string, string]
}

const BRAND_MARK: readonly [string, string] = ['#ededed', '#dd6300']
const BRAND_ACCENT: readonly [string, string] = ['#fa934e', '#dd6300']

const ANSI_NAMES = [
  'black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white',
  'brightBlack', 'brightRed', 'brightGreen', 'brightYellow', 'brightBlue', 'brightMagenta', 'brightCyan', 'brightWhite',
] as const

/** A theme's fixed colours; «Anclav» has its first four from the app's tokens. */
const THEMES: Record<ThemeId, Omit<TerminalColours, 'accent'>> = {
  anclav: {
    background: '', foreground: '', cursor: '', selectionBackground: '',
    // Every colour but black (a background by convention) clears 4.5:1 against
    // the app's background; the bright ones are lighter than the normal ones and
    // the greys (bright black, white) sit apart from the text's own colour.
    ansi: ['#3b404b', '#ea7780', '#a2cc84', '#ecc983', '#6bb7f5', '#cf80e3', '#5fc0cc', '#c4cad6',
      '#7f8798', '#ff8f98', '#b5e394', '#f7d99b', '#8ccaff', '#e29bf5', '#80d8e4', '#ffffff'],
  },
  graphite: {
    background: '#111214', foreground: '#d4d4d4', cursor: '#d4d4d4', selectionBackground: '#ffffff33',
    ansi: ['#2a2b2e', '#d16969', '#8fbf7f', '#d7ba7d', '#7aa6da', '#b48ead', '#79c0c0', '#c8c8c8',
      '#5a5b5f', '#e07a7a', '#a3d391', '#e5c98f', '#92b8e6', '#c59fc0', '#8fd0d0', '#f0f0f0'],
  },
  'tokyo-night': {
    background: '#1a1b26', foreground: '#c0caf5', cursor: '#c0caf5', selectionBackground: '#33467c',
    ansi: ['#15161e', '#f7768e', '#9ece6a', '#e0af68', '#7aa2f7', '#bb9af7', '#7dcfff', '#a9b1d6',
      '#414868', '#f7768e', '#9ece6a', '#e0af68', '#7aa2f7', '#bb9af7', '#7dcfff', '#c0caf5'],
  },
  nord: {
    background: '#2e3440', foreground: '#d8dee9', cursor: '#d8dee9', selectionBackground: '#434c5e',
    ansi: ['#3b4252', '#bf616a', '#a3be8c', '#ebcb8b', '#81a1c1', '#b48ead', '#88c0d0', '#e5e9f0',
      '#4c566a', '#bf616a', '#a3be8c', '#ebcb8b', '#81a1c1', '#b48ead', '#8fbcbb', '#eceff4'],
  },
  'gruvbox-dark': {
    background: '#282828', foreground: '#ebdbb2', cursor: '#ebdbb2', selectionBackground: '#504945',
    ansi: ['#282828', '#cc241d', '#98971a', '#d79921', '#458588', '#b16286', '#689d6a', '#a89984',
      '#928374', '#fb4934', '#b8bb26', '#fabd2f', '#83a598', '#d3869b', '#8ec07c', '#ebdbb2'],
  },
}

export const THEME_LABELS: Record<ThemeId, string> = {
  anclav: 'anclav',
  graphite: t('Graphite'),
  'tokyo-night': 'Tokyo Night',
  nord: 'Nord',
  'gruvbox-dark': 'Gruvbox',
}

export const THEME_IDS = Object.keys(THEMES) as ThemeId[]

const hex2 = (n: number) => n.toString(16).padStart(2, '0')

/** Resolve a CSS token into a colour xterm understands: xterm reads neither
 *  `var()` nor `oklch()`, so a dot is drawn in the token's colour and read back
 *  as `#rrggbbaa`. Empty when it cannot be read (no page in tests). */
function tokenColour(name: string): string {
  try {
    const probe = document.createElement('span')
    probe.style.color = `var(${name})`
    document.body.appendChild(probe)
    const resolved = getComputedStyle(probe).color
    probe.remove()
    const canvas = document.createElement('canvas')
    canvas.width = 1
    canvas.height = 1
    const ctx = canvas.getContext('2d', { willReadFrequently: true })
    if (!ctx || !resolved) return ''
    ctx.fillStyle = resolved
    ctx.fillRect(0, 0, 1, 1)
    const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data
    return `#${hex2(r)}${hex2(g)}${hex2(b)}${hex2(a)}`
  } catch {
    return ''
  }
}

/** A theme's colours, the app's tokens read for «Anclav» (its accent is the
 *  app's brand accent; the others' is their blue). */
export function themeColours(id: ThemeId): TerminalColours {
  const theme = THEMES[id] ?? THEMES.anclav
  if (theme.background) return { ...theme, accent: [theme.ansi[12], theme.ansi[4]], mark: BRAND_MARK }
  const foreground = tokenColour('--terminal-foreground')
  const accentText = tokenColour('--brand-accent-text') || BRAND_ACCENT[0]
  const accentFill = tokenColour('--brand-accent') || BRAND_ACCENT[1]
  return {
    ...theme,
    background: tokenColour('--terminal-background'),
    foreground,
    cursor: tokenColour('--terminal-cursor'),
    selectionBackground: tokenColour('--terminal-selection-background'),
    accent: [accentText, accentFill],
    mark: [foreground || BRAND_MARK[0], accentFill],
  }
}

/** What the settings' list shows of a theme: its background and three colours. */
export function themeSwatch(id: ThemeId): string[] {
  const c = themeColours(id)
  return [c.background, c.ansi[1], c.ansi[2], c.ansi[4]]
}

/** The colours as xterm's theme: what could not be read stays xterm's own. */
export function xtermTheme(colours: TerminalColours): Record<string, string> {
  const named = Object.fromEntries(ANSI_NAMES.map((name, i) => [name, colours.ansi[i]]))
  const out: Record<string, string> = {
    ...named,
    background: colours.background,
    foreground: colours.foreground,
    cursor: colours.cursor,
    cursorAccent: colours.background,
    selectionBackground: colours.selectionBackground,
  }
  return Object.fromEntries(Object.entries(out).filter(([, v]) => v))
}
