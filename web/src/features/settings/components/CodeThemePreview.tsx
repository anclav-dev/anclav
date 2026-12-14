/* Live 4-line syntax-highlighted code + diff preview card shown directly under
   «Code theme» in Settings → Appearance → Code. Reflects the chosen code theme,
   code font (`--font-mono`) and code size (`--code-font-size`) live. */
import { DEFAULT_CODE_THEME, getCodeTheme, type CodeThemeId } from '~/shared/code-themes'
import { t } from '~/shared/i18n'

type PreviewToken = {
  text: string
  tone?: 'fg' | 'comment' | 'keyword' | 'string' | 'number' | 'title' | 'type' | 'attr' | 'meta'
}

type PreviewLine = {
  no: number
  kind: 'context' | 'removed' | 'added'
  tokens: readonly PreviewToken[]
}

const SAMPLE_LINES: readonly PreviewLine[] = [
  {
    no: 1,
    kind: 'context',
    tokens: [{ text: '// Isolate each machine on its own route', tone: 'comment' }],
  },
  {
    no: 2,
    kind: 'context',
    tokens: [
      { text: 'export ', tone: 'keyword' },
      { text: 'function ', tone: 'keyword' },
      { text: 'route', tone: 'title' },
      { text: '(' },
      { text: 'port', tone: 'attr' },
      { text: ': ' },
      { text: 'Port', tone: 'type' },
      { text: '): ' },
      { text: 'Url', tone: 'type' },
      { text: ' {' },
    ],
  },
  {
    no: 3,
    kind: 'removed',
    tokens: [
      { text: '  ' },
      { text: 'return ', tone: 'keyword' },
      { text: 'connect', tone: 'title' },
      { text: '(' },
      { text: '"127.0.0.1"', tone: 'string' },
      { text: ', ' },
      { text: '8080', tone: 'number' },
      { text: ')' },
    ],
  },
  {
    no: 4,
    kind: 'added',
    tokens: [
      { text: '  ' },
      { text: 'return ', tone: 'keyword' },
      { text: 'connect', tone: 'title' },
      { text: '(' },
      { text: '"10.0.0.1"', tone: 'string' },
      { text: ', ' },
      { text: '443', tone: 'number' },
      { text: ')' },
    ],
  },
]

export function CodeThemePreview({ theme }: { theme: CodeThemeId }) {
  const entry = getCodeTheme(theme)
  const c = entry.tokens
  const themeName = entry.id === 'anclav-dark' ? t('anclav dark') : entry.label

  return (
    <div
      data-slot="code-theme-preview"
      data-code-theme={entry.id}
      aria-label={t('Code theme preview: {name}', { name: themeName })}
      className="overflow-hidden rounded-md border border-border/60 py-1.5 font-mono text-xs select-none"
      style={{
        backgroundColor: entry.id === DEFAULT_CODE_THEME ? 'var(--card)' : c.bg,
        color: entry.id === DEFAULT_CODE_THEME ? 'var(--foreground)' : c.fg,
        fontFamily: 'var(--font-mono)',
        fontSize: 'var(--code-font-size, var(--text-xs))',
      }}
    >
      {SAMPLE_LINES.map(line => {
        const bg = line.kind === 'added' ? c.addedBg : line.kind === 'removed' ? c.removedBg : undefined
        const marker = line.kind === 'added' ? '+' : line.kind === 'removed' ? '-' : ' '
        const markerColor = line.kind === 'added' ? c.addedFg : line.kind === 'removed' ? c.removedFg : c.comment
        return (
          <div
            key={line.no}
            data-diff={line.kind}
            className="flex items-baseline whitespace-pre px-2.5"
            style={bg ? { backgroundColor: bg } : undefined}
          >
            <span aria-hidden className="w-4 shrink-0 text-end tabular-nums" style={{ color: c.comment }}>
              {line.no}
            </span>
            <span aria-hidden className="w-5 shrink-0 text-center" style={{ color: markerColor }}>
              {marker}
            </span>
            <span className="min-w-0 truncate">
              {line.tokens.map((tok, idx) => (
                <span key={idx} style={tok.tone ? { color: c[tok.tone] } : undefined}>
                  {tok.text}
                </span>
              ))}
            </span>
          </div>
        )
      })}
    </div>
  )
}
