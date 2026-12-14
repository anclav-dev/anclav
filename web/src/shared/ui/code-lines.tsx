/* Lines of a text with their numbers (veil's file view): mono 12/16, the
   numbers in a quiet column that stays put when the text scrolls sideways
   and is never selected with it. Wrapped or not; coloured where `painted`
   has a line (`use-highlight.ts`), plain after it. Hidden characters show by
   their codes (`VisibleText`). Long texts mount only the blocks near view. */
import { Fragment, memo, useMemo } from 'react'

import { cn } from '~/shared/lib/cn'
import type { Run } from '~/shared/lib/highlight'
import { NearView } from '~/shared/ui/near-view'
import { syntaxStyle } from '~/shared/ui/syntax-theme'
import { VisibleText } from '~/shared/ui/visible-text'

/** Lines mounted together, only near the view. */
const BLOCK_LINES = 200
/** A line's height (`text-xs`), for the space of blocks far from view. */
const LINE_PX = 16

export function CodeLines({ lines, painted, wrap }: {
  lines: string[]
  painted: Run[][] | null
  wrap: boolean
}) {
  const digits = String(lines.length).length
  // Sliced once per text, so a block whose lines did not change is not drawn again.
  const blocks = useMemo(() => {
    const out: { start: number; lines: string[]; painted: Run[][] | null }[] = []
    for (let start = 0; start < lines.length; start += BLOCK_LINES) {
      out.push({
        start,
        lines: lines.slice(start, start + BLOCK_LINES),
        painted: painted?.slice(start, start + BLOCK_LINES) ?? null,
      })
    }
    return out
  }, [lines, painted])
  return (
    <div className={cn('min-h-full py-2 font-mono text-xs text-foreground [tab-size:4]', !wrap && 'w-max min-w-full')}
      style={{
        fontSize: 'var(--code-font-size, var(--text-xs))',
        backgroundColor: 'var(--code-surface, var(--card))',
        color: 'var(--code-fg, var(--foreground))',
      }}>
      {blocks.map(b => (
        <NearView key={b.start} estimate={b.lines.length * LINE_PX}>
          <Block start={b.start} lines={b.lines} painted={b.painted} wrap={wrap} digits={digits} />
        </NearView>
      ))}
    </div>
  )
}

const Block = memo(function Block({ start, lines, painted, wrap, digits }: {
  start: number
  lines: string[]
  painted: Run[][] | null
  wrap: boolean
  digits: number
}) {
  return lines.map((line, i) => {
    const runs = painted?.[i]
    return (
      <div key={i} className="flex min-h-4">
        <span aria-hidden className="sticky start-0 shrink-0 px-4 text-end text-muted-foreground/60 tabular-nums select-none"
          style={{ minWidth: `calc(${digits}ch + 2rem)`, backgroundColor: 'var(--code-surface, var(--card))' }}>
          {start + i + 1}
        </span>
        <span className={cn('min-w-0 pe-4', wrap ? 'whitespace-pre-wrap break-all' : 'whitespace-pre')}>
          <Line line={line} runs={runs} />
        </span>
      </div>
    )
  })
})

function Line({ line, runs }: { line: string; runs: Run[] | undefined }) {
  if (!runs) return <VisibleText text={line} />
  return runs.map((run, k) => <span key={k} style={syntaxStyle(run.scopes)}><VisibleText text={run.text} /></span>)
}

/** Lines without numbers, joined as the text was (a code block in a page). */
export function PaintedText({ lines, painted }: { lines: string[]; painted: Run[][] | null }) {
  return lines.map((line, i) => (
    <Fragment key={i}>
      {i > 0 ? '\n' : null}
      <Line line={line} runs={painted?.[i]} />
    </Fragment>
  ))
}
