/* Curated dark syntax-highlighting themes for Settings → Appearance → Code.
   Pure TypeScript token maps (no React, no DOM, zero extra dependencies)
   applied to `:root` as `--code-*` custom properties so open files, code
   blocks and the live preview update immediately. */

export type CodeThemeId =
  | 'anclav-dark'
  | 'github-dark'
  | 'github-dark-dimmed'
  | 'one-dark-pro'
  | 'dracula'
  | 'nord'
  | 'tokyo-night'
  | 'catppuccin-mocha'
  | 'vitesse-dark'
  | 'monokai'
  | 'night-owl'
  | 'rose-pine'
  | 'kanagawa'
  | 'gruvbox-dark'
  | 'ayu-dark'
  | 'solarized-dark'
  | 'vesper'

export type CodeThemeTokens = {
  bg: string
  fg: string
  comment: string
  keyword: string
  string: string
  number: string
  title: string
  type: string
  attr: string
  meta: string
  addedBg: string
  addedFg: string
  removedBg: string
  removedFg: string
}

export type CodeThemeEntry = {
  id: CodeThemeId
  label: string
  tokens: CodeThemeTokens
}

export const DEFAULT_CODE_THEME: CodeThemeId = 'anclav-dark'

export const CODE_THEMES: readonly CodeThemeEntry[] = [
  {
    id: 'anclav-dark',
    label: 'anclav dark',
    tokens: {
      bg: '#161616', fg: '#ededed', comment: '#737373', keyword: '#ff678d',
      string: '#5ecc71', number: '#68cdf2', title: '#9d6afb', type: '#d568ea',
      attr: '#ffa359', meta: '#ffab16',
      addedBg: '#13281d', addedFg: '#5ecc71', removedBg: '#2b151a', removedFg: '#ff678d',
    },
  },
  {
    id: 'github-dark',
    label: 'GitHub Dark',
    tokens: {
      bg: '#0d1117', fg: '#e6edf3', comment: '#8b949e', keyword: '#ff7b72',
      string: '#a5d6ff', number: '#79c0ff', title: '#d2a8ff', type: '#ffa657',
      attr: '#79c0ff', meta: '#d2a8ff',
      addedBg: '#12261e', addedFg: '#3fb950', removedBg: '#2e161a', removedFg: '#f85149',
    },
  },
  {
    id: 'github-dark-dimmed',
    label: 'GitHub Dark Dimmed',
    tokens: {
      bg: '#22272e', fg: '#adbac7', comment: '#768390', keyword: '#f47067',
      string: '#96d0ff', number: '#6cb6ff', title: '#dcbdfb', type: '#f69d50',
      attr: '#6cb6ff', meta: '#dcbdfb',
      addedBg: '#1b3124', addedFg: '#57ab5a', removedBg: '#371e22', removedFg: '#e5534b',
    },
  },
  {
    id: 'one-dark-pro',
    label: 'One Dark Pro',
    tokens: {
      bg: '#282c34', fg: '#abb2bf', comment: '#5c6370', keyword: '#c678dd',
      string: '#98c379', number: '#d19a66', title: '#61afef', type: '#e5c07b',
      attr: '#e06c75', meta: '#56b6c2',
      addedBg: '#23362a', addedFg: '#98c379', removedBg: '#3a2328', removedFg: '#e06c75',
    },
  },
  {
    id: 'dracula',
    label: 'Dracula',
    tokens: {
      bg: '#282a36', fg: '#f8f8f2', comment: '#6272a4', keyword: '#ff79c6',
      string: '#f1fa8c', number: '#bd93f9', title: '#50fa7b', type: '#8be9fd',
      attr: '#ffb86c', meta: '#ff79c6',
      addedBg: '#1e3529', addedFg: '#50fa7b', removedBg: '#3c202c', removedFg: '#ff5555',
    },
  },
  {
    id: 'nord',
    label: 'Nord',
    tokens: {
      bg: '#2e3440', fg: '#d8dee9', comment: '#616e88', keyword: '#81a1c1',
      string: '#a3be8c', number: '#b48ead', title: '#88c0d0', type: '#8fbcbb',
      attr: '#d08770', meta: '#5e81ac',
      addedBg: '#283933', addedFg: '#a3be8c', removedBg: '#3d2a32', removedFg: '#bf616a',
    },
  },
  {
    id: 'tokyo-night',
    label: 'Tokyo Night',
    tokens: {
      bg: '#1a1b26', fg: '#c0caf5', comment: '#565f89', keyword: '#bb9af7',
      string: '#9ece6a', number: '#ff9e64', title: '#7aa2f7', type: '#2ac3de',
      attr: '#73daca', meta: '#7dcfff',
      addedBg: '#1b2c25', addedFg: '#9ece6a', removedBg: '#311d28', removedFg: '#f7768e',
    },
  },
  {
    id: 'catppuccin-mocha',
    label: 'Catppuccin Mocha',
    tokens: {
      bg: '#1e1e2e', fg: '#cdd6f4', comment: '#6c7086', keyword: '#cba6f7',
      string: '#a6e3a1', number: '#fab387', title: '#89b4fa', type: '#f9e2af',
      attr: '#94e2d5', meta: '#f38ba8',
      addedBg: '#1f322a', addedFg: '#a6e3a1', removedBg: '#36212c', removedFg: '#f38ba8',
    },
  },
  {
    id: 'vitesse-dark',
    label: 'Vitesse Dark',
    tokens: {
      bg: '#121212', fg: '#dbd7ca', comment: '#758575', keyword: '#4d9375',
      string: '#c98a7d', number: '#4c9a91', title: '#80a665', type: '#5da994',
      attr: '#bd976a', meta: '#cb7676',
      addedBg: '#16271d', addedFg: '#4d9375', removedBg: '#2c1718', removedFg: '#cb7676',
    },
  },
  {
    id: 'monokai',
    label: 'Monokai',
    tokens: {
      bg: '#272822', fg: '#f8f8f2', comment: '#75715e', keyword: '#f92672',
      string: '#e6db74', number: '#ae81ff', title: '#a6e22e', type: '#66d9ef',
      attr: '#fd971f', meta: '#f92672',
      addedBg: '#27351f', addedFg: '#a6e22e', removedBg: '#3c1e26', removedFg: '#f92672',
    },
  },
  {
    id: 'night-owl',
    label: 'Night Owl',
    tokens: {
      bg: '#011627', fg: '#d6deeb', comment: '#637777', keyword: '#c792ea',
      string: '#ecc48d', number: '#f78c6c', title: '#82aaff', type: '#ffcb8b',
      attr: '#addb67', meta: '#7fdbca',
      addedBg: '#0c2928', addedFg: '#addb67', removedBg: '#2a1424', removedFg: '#ef5350',
    },
  },
  {
    id: 'rose-pine',
    label: 'Rosé Pine',
    tokens: {
      bg: '#191724', fg: '#e0def4', comment: '#6e6a86', keyword: '#31748f',
      string: '#f6c177', number: '#ebbcba', title: '#ebbcba', type: '#9ccfd8',
      attr: '#c4a7e7', meta: '#eb6f92',
      addedBg: '#1b2b30', addedFg: '#9ccfd8', removedBg: '#321c2a', removedFg: '#eb6f92',
    },
  },
  {
    id: 'kanagawa',
    label: 'Kanagawa',
    tokens: {
      bg: '#1f1f28', fg: '#dcd7ba', comment: '#727169', keyword: '#957fb8',
      string: '#98bb6c', number: '#d27e99', title: '#7e9cd8', type: '#7aa89f',
      attr: '#e6c384', meta: '#ffa066',
      addedBg: '#243025', addedFg: '#98bb6c', removedBg: '#362126', removedFg: '#e82424',
    },
  },
  {
    id: 'gruvbox-dark',
    label: 'Gruvbox Dark',
    tokens: {
      bg: '#282828', fg: '#ebdbb2', comment: '#928374', keyword: '#fb4934',
      string: '#b8bb26', number: '#d3869b', title: '#fabd2f', type: '#8ec07c',
      attr: '#fe8019', meta: '#83a598',
      addedBg: '#2c3322', addedFg: '#b8bb26', removedBg: '#3c2220', removedFg: '#fb4934',
    },
  },
  {
    id: 'ayu-dark',
    label: 'Ayu Dark',
    tokens: {
      bg: '#0b0e14', fg: '#bfbdb6', comment: '#636a72', keyword: '#ff8f40',
      string: '#aad94c', number: '#d2a6ff', title: '#ffb454', type: '#59c2ff',
      attr: '#f07178', meta: '#e6b450',
      addedBg: '#142417', addedFg: '#7fd962', removedBg: '#2b151a', removedFg: '#f07178',
    },
  },
  {
    id: 'solarized-dark',
    label: 'Solarized Dark',
    tokens: {
      bg: '#002b36', fg: '#839496', comment: '#586e75', keyword: '#859900',
      string: '#2aa198', number: '#d33682', title: '#268bd2', type: '#b58900',
      attr: '#cb4b16', meta: '#6c71c4',
      addedBg: '#0c352f', addedFg: '#859900', removedBg: '#2f2027', removedFg: '#dc322f',
    },
  },
  {
    id: 'vesper',
    label: 'Vesper',
    tokens: {
      bg: '#101010', fg: '#ffffff', comment: '#8b8b8b', keyword: '#a0a0a0',
      string: '#99ffe4', number: '#ffc799', title: '#ffc799', type: '#ffc799',
      attr: '#a0a0a0', meta: '#99ffe4',
      addedBg: '#122923', addedFg: '#99ffe4', removedBg: '#2c1518', removedFg: '#ff8080',
    },
  },
]

const THEME_MAP = new Map<CodeThemeId, CodeThemeEntry>(CODE_THEMES.map(entry => [entry.id, entry]))

export const CODE_THEME_IDS: readonly CodeThemeId[] = CODE_THEMES.map(entry => entry.id)

export function isCodeTheme(value: unknown): value is CodeThemeId {
  return typeof value === 'string' && THEME_MAP.has(value as CodeThemeId)
}

export function getCodeTheme(id: CodeThemeId): CodeThemeEntry {
  return THEME_MAP.get(id) ?? CODE_THEMES[0]!
}

const CODE_VAR_KEYS = [
  '--code-surface', '--code-fg', '--code-comment', '--code-keyword',
  '--code-string', '--code-number', '--code-title', '--code-type',
  '--code-attr', '--code-meta', '--code-added-bg', '--code-added-fg',
  '--code-removed-bg', '--code-removed-fg',
] as const

/** `:root` CSS custom properties for the selected syntax theme. Empty strings
 *  for `DEFAULT_CODE_THEME` let `applyAppearance` remove overrides so `:root`
 *  stays clean and code surfaces follow `--card`/`--foreground`. */
export function codeThemeVars(id: CodeThemeId): Record<string, string> {
  if (id === DEFAULT_CODE_THEME) {
    return Object.fromEntries(CODE_VAR_KEYS.map(key => [key, '']))
  }
  const t = getCodeTheme(id).tokens
  return {
    '--code-surface': t.bg,
    '--code-fg': t.fg,
    '--code-comment': t.comment,
    '--code-keyword': t.keyword,
    '--code-string': t.string,
    '--code-number': t.number,
    '--code-title': t.title,
    '--code-type': t.type,
    '--code-attr': t.attr,
    '--code-meta': t.meta,
    '--code-added-bg': t.addedBg,
    '--code-added-fg': t.addedFg,
    '--code-removed-bg': t.removedBg,
    '--code-removed-fg': t.removedFg,
  }
}
