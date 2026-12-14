/* Live 4-line syntax-highlighted code + Veil-style diff preview card shown
   directly under «Code theme» in Settings → Appearance → Code. Reflects the
   chosen code theme, code font (`--font-mono`) and code size (`--code-font-size`)
   live with 3px left change bars, dual line-number gutters, and word-level
   change emphasis matching `DiffView`. */
import { DEFAULT_CODE_THEME, getCodeTheme, type CodeThemeId } from '~/shared/code-themes'
import { t } from '~/shared/i18n'

type PreviewToken = {
  text: string
  tone?: 'fg' | 'comment' | 'keyword' | 'string' | 'number' | 'title' | 'type' | 'attr' | 'meta'
  changed?: boolean
}

type PreviewLine = {
  key: string
  oldNo: number | null
  newNo: number | null
  kind: 'context' | 'removed' | 'added'
  tokens: readonly PreviewToken[]
}

const SAMPLE_LINES: readonly PreviewLine[] = [
  {
    key: 'c1',
    oldNo: 1,
    newNo: 1,
    kind: 'context',
    tokens: [{ text: '// Isolate each machine on its own route', tone: 'comment' }],
  },
  {
    key: 'c2',
    oldNo: 2,
    newNo: 2,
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
    key: 'r3',
    oldNo: 3,
    newNo: null,
    kind: 'removed',
    tokens: [
      { text: '  ' },
      { text: 'return ', tone: 'keyword' },
      { text: 'connect', tone: 'title' },
      { text: '(' },
      { text: '"127.0.0.1"', tone: 'string', changed: true },
      { text: ', ' },
      { text: '8080', tone: 'number', changed: true },
      { text: ')' },
    ],
  },
  {
    key: 'a3',
    oldNo: null,
    newNo: 3,
    kind: 'added',
    tokens: [
      { text: '  ' },
      { text: 'return ', tone: 'keyword' },
      { text: 'connect', tone: 'title' },
      { text: '(' },
      { text: '"10.0.0.1"', tone: 'string', changed: true },
      { text: ', ' },
      { text: '443', tone: 'number', changed: true },
      { text: ')' },
    ],
  },
]

export function CodeThemePreview({ theme }: { theme: CodeThemeId }) {
  const entry = getCodeTheme(theme)
  const c = entry.tokens
  const themeName = entry.id === 'anclav-dark' ? t('anclav dark') : entry.label
  const surface = entry.id === DEFAULT_CODE_THEME ? 'var(--card)' : c.bg

  return (
    <div
      data-slot="code-theme-preview"
      data-code-theme={entry.id}
      aria-label={t('Code theme preview: {name}', { name: themeName })}
      className="overflow-hidden rounded-md border border-border/60 font-mono text-xs select-none"
      style={{
        backgroundColor: surface,
        color: entry.id === DEFAULT_CODE_THEME ? 'var(--foreground)' : c.fg,
        fontFamily: 'var(--font-mono)',
        fontSize: 'var(--code-font-size, var(--text-xs))',
      }}
    >
      <div className="flex items-center justify-between border-b border-border/60 bg-muted/40 px-2.5 py-1 text-2xs">
        <span style={{ color: c.comment }}>route.ts</span>
        <span className="inline-flex items-center gap-1.5 tabular-nums">
          <span style={{ color: c.addedFg }}>+1</span>
          <span style={{ color: c.removedFg }}>−1</span>
          <span aria-hidden className="inline-flex items-center gap-0.5">
            <span className="size-1.5 rounded-xs" style={{ backgroundColor: c.addedFg }} />
            <span className="size-1.5 rounded-xs" style={{ backgroundColor: c.removedFg }} />
          </span>
        </span>
      </div>
      <div className="py-1">
        {SAMPLE_LINES.map(line => {
          const isAdd = line.kind === 'added'
          const isDel = line.kind === 'removed'
          const bg = isAdd ? c.addedBg : isDel ? c.removedBg : undefined
          const bar = isAdd ? c.addedFg : isDel ? c.removedFg : undefined
          const wordBg = isAdd
            ? `color-mix(in srgb, ${c.addedFg} 26%, transparent)`
            : isDel
              ? `color-mix(in srgb, ${c.removedFg} 26%, transparent)`
              : undefined
          const gutterBg = isAdd
            ? `color-mix(in srgb, ${c.addedFg} 14%, ${surface})`
            : isDel
              ? `color-mix(in srgb, ${c.removedFg} 14%, ${surface})`
              : undefined
          const marker = isAdd ? '+' : isDel ? '−' : ' '
          const markerColor = isAdd ? c.addedFg : isDel ? c.removedFg : c.comment
          return (
            <div
              key={line.key}
              data-diff={line.kind}
              className="flex items-stretch whitespace-pre leading-5"
              style={{
                backgroundColor: bg,
                boxShadow: bar ? `inset 3px 0 0 ${bar}` : undefined,
              }}
            >
              <span
                aria-hidden
                className="flex shrink-0 items-center border-e border-border/60 ps-2"
                style={{
                  backgroundColor: gutterBg,
                  boxShadow: bar ? `inset 3px 0 0 ${bar}` : undefined,
                }}
              >
                <span className="w-4 text-end tabular-nums opacity-70" style={{ color: c.comment }}>
                  {line.oldNo ?? ''}
                </span>
                <span className="w-4 text-end tabular-nums opacity-70" style={{ color: c.comment }}>
                  {line.newNo ?? ''}
                </span>
                <span className="w-4 text-center font-medium" style={{ color: markerColor }}>
                  {marker}
                </span>
              </span>
              <span className="min-w-0 truncate px-2">
                {line.tokens.map((tok, idx) => (
                  <span
                    key={idx}
                    className={tok.changed ? 'rounded-xs' : undefined}
                    style={{
                      ...(tok.tone ? { color: c[tok.tone] } : {}),
                      ...(tok.changed && wordBg ? { backgroundColor: wordBg } : {}),
                    }}
                  >
                    {tok.text}
                  </span>
                ))}
              </span>
            </div>
          )
        })}
      </div>
    </div>
  )
}
