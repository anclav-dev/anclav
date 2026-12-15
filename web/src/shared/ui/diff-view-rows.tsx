/* Line, gutter, word-level highlight, hunk divider, and diffstat renderers for
   `DiffView` (Veil / `@pierre/diffs` aesthetic: 3px left bars, dual tabular
   gutters, word-alt inline highlights, simple hunk separators, full
   `<VisibleText />` rendering for hidden Unicode safety). */
import { ChevronsUpDownIcon } from 'lucide-react'
import { Fragment, memo } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import type { Run } from '~/shared/lib/highlight'
import {
  buildSplitRows, diffStatBlocks, overlayWordMarks, type DiffHunk, type DiffLine,
} from '~/shared/lib/unified-diff'
import { DIFF_TOKENS, syntaxStyle } from '~/shared/ui/syntax-theme'
import { VisibleText } from '~/shared/ui/visible-text'

export type PaintedSides = {
  oldLines: Map<DiffLine, Run[] | undefined>
  newLines: Map<DiffLine, Run[] | undefined>
}

const LINE_STYLE = { lineHeight: '20px' } as const

function rowColors(kind: DiffLine['kind']) {
  if (kind === 'added') {
    return {
      bg: DIFF_TOKENS.addedBg,
      gutterBg: DIFF_TOKENS.addedGutterBg,
      wordBg: DIFF_TOKENS.addedWordBg,
      bar: DIFF_TOKENS.addedBar,
      sign: '+',
      signColor: DIFF_TOKENS.addedBar,
    }
  }
  if (kind === 'removed') {
    return {
      bg: DIFF_TOKENS.removedBg,
      gutterBg: DIFF_TOKENS.removedGutterBg,
      wordBg: DIFF_TOKENS.removedWordBg,
      bar: DIFF_TOKENS.removedBar,
      sign: '−',
      signColor: DIFF_TOKENS.removedBar,
    }
  }
  return {
    bg: undefined,
    gutterBg: DIFF_TOKENS.surface,
    wordBg: undefined,
    bar: undefined,
    sign: ' ',
    signColor: DIFF_TOKENS.muted,
  }
}

/** 5-slot GitHub / Veil-style proportional diffstat meter beside `+N −M`. */
export function DiffStatMeter({ added, removed }: { added: number; removed: number }) {
  const blocks = diffStatBlocks(added, removed, 5)
  return (
    <span className="inline-flex shrink-0 items-center gap-0.5" aria-hidden="true">
      {blocks.map((slot, idx) => (
        <span
          key={idx}
          className={cn('size-1.5 rounded-xs', slot === 'neutral' && 'bg-border/60')}
          style={
            slot === 'add' ? { backgroundColor: DIFF_TOKENS.addedBar }
              : slot === 'del' ? { backgroundColor: DIFF_TOKENS.removedBar }
                : undefined
          }
        />
      ))}
    </span>
  )
}

/** Quiet Veil-style hunk separator (`hunkSeparators: 'simple'`). */
export function DiffHunkDivider({ hunk, first }: { hunk: DiffHunk; first: boolean }) {
  const oldEnd = hunk.oldCount > 0 ? hunk.oldStart + hunk.oldCount - 1 : hunk.oldStart
  const newEnd = hunk.newCount > 0 ? hunk.newStart + hunk.newCount - 1 : hunk.newStart
  const range = hunk.oldCount === 0
    ? `L${hunk.newStart}–${newEnd}`
    : hunk.newCount === 0
      ? `L${hunk.oldStart}–${oldEnd}`
      : `@@ -${hunk.oldStart},${hunk.oldCount} +${hunk.newStart},${hunk.newCount} @@`
  return (
    <div
      data-diff-hunk=""
      className={cn(
        'flex items-center gap-2 border-b border-border/60 px-3 py-1 text-2xs select-none',
        !first && 'border-t',
      )}
      style={{ backgroundColor: DIFF_TOKENS.hunkBg, color: DIFF_TOKENS.muted }}
    >
      <ChevronsUpDownIcon aria-hidden className="size-3 shrink-0 opacity-70" />
      <span className="shrink-0 font-mono tabular-nums">{range}</span>
      {hunk.context ? (
        <span className="min-w-0 truncate font-mono opacity-90">
          <VisibleText text={hunk.context} />
        </span>
      ) : null}
    </div>
  )
}

function NoNewlineRow() {
  return (
    <div
      className="flex items-center gap-1.5 px-3 py-0.5 text-2xs italic select-none"
      style={{ color: DIFF_TOKENS.muted }}
    >
      <span>⊘ {t('No newline at end of file')}</span>
    </div>
  )
}

/** Syntax-highlighted line text with word-level emphasis and `<VisibleText />`. */
function DiffLineText({ line, runs, wordBg, wrap }: {
  line: DiffLine
  runs: Run[] | undefined
  wordBg: string | undefined
  wrap: boolean
}) {
  const chunks = overlayWordMarks(runs, line.text, line.segments)
  return (
    <span
      data-diff-code=""
      className={cn(
        'min-w-0 flex-1 pe-3 ps-2',
        wrap ? 'whitespace-pre-wrap [overflow-wrap:anywhere]' : 'whitespace-pre',
      )}
    >
      {line.text.length === 0 ? '\u00A0' : chunks.map((chunk, i) => {
        const syn = syntaxStyle(chunk.scopes)
        if (!chunk.changed || !wordBg) {
          return syn
            ? <span key={i} style={syn}><VisibleText text={chunk.text} /></span>
            : <Fragment key={i}><VisibleText text={chunk.text} /></Fragment>
        }
        return (
          <mark
            key={i}
            data-diff-word="changed"
            className="rounded-xs text-inherit"
            style={{ ...syn, backgroundColor: wordBg }}
          >
            <VisibleText text={chunk.text} />
          </mark>
        )
      })}
    </span>
  )
}

/** Unified (stacked) hunk body: dual line-number gutters + 3px indicator bar. */
export const UnifiedHunkRows = memo(function UnifiedHunkRows({ hunk, painted, digits, wrap }: {
  hunk: DiffHunk
  painted: PaintedSides
  digits: number
  wrap: boolean
}) {
  const colW = `calc(${digits}ch + 0.75rem)`
  return (
    <div>
      {hunk.lines.map((line, idx) => {
        if (line.kind === 'noNewline') return <NoNewlineRow key={idx} />
        const c = rowColors(line.kind)
        const runs = line.kind === 'removed' ? painted.oldLines.get(line) : painted.newLines.get(line)
        return (
          <div
            key={idx}
            data-diff={line.kind}
            className="flex min-h-5 items-stretch"
            style={{
              ...LINE_STYLE,
              backgroundColor: c.bg,
              boxShadow: c.bar ? `inset 3px 0 0 ${c.bar}` : undefined,
            }}
          >
            <span
              aria-hidden
              className="sticky start-0 flex shrink-0 border-e border-border/60 select-none"
              style={{
                backgroundColor: c.gutterBg,
                boxShadow: c.bar ? `inset 3px 0 0 ${c.bar}` : undefined,
              }}
            >
              <span
                className="inline-block pe-1.5 ps-2.5 text-end tabular-nums opacity-70"
                style={{ minWidth: colW, color: DIFF_TOKENS.muted }}
              >
                {line.oldNo ?? ''}
              </span>
              <span
                className="inline-block pe-1.5 text-end tabular-nums opacity-70"
                style={{ minWidth: colW, color: DIFF_TOKENS.muted }}
              >
                {line.newNo ?? ''}
              </span>
              <span className="inline-block w-4 text-center font-medium" style={{ color: c.signColor }}>
                {c.sign}
              </span>
            </span>
            <DiffLineText line={line} runs={runs} wordBg={c.wordBg} wrap={wrap} />
          </div>
        )
      })}
    </div>
  )
})

function SplitCell({ line, side, runs, digits, wrap }: {
  line: DiffLine | null
  side: 'left' | 'right'
  runs: Run[] | undefined
  digits: number
  wrap: boolean
}) {
  const colW = `calc(${digits}ch + 0.875rem)`
  if (!line) {
    return (
      <div
        className="flex min-h-5 min-w-0 items-stretch"
        style={{ ...LINE_STYLE, backgroundColor: DIFF_TOKENS.emptyBg }}
      >
        <span
          aria-hidden
          className="shrink-0 border-e border-border/60 select-none"
          style={{ minWidth: `calc(${colW} + 1rem)` }}
        />
      </div>
    )
  }
  const c = rowColors(line.kind)
  const lineNo = side === 'left' ? line.oldNo : line.newNo
  return (
    <div
      data-diff={line.kind}
      className="flex min-h-5 min-w-0 items-stretch"
      style={{
        ...LINE_STYLE,
        backgroundColor: c.bg,
        boxShadow: c.bar ? `inset 3px 0 0 ${c.bar}` : undefined,
      }}
    >
      <span
        aria-hidden
        className="flex shrink-0 border-e border-border/60 select-none"
        style={{
          backgroundColor: c.gutterBg,
          boxShadow: c.bar ? `inset 3px 0 0 ${c.bar}` : undefined,
        }}
      >
        <span
          className="inline-block pe-1.5 ps-2.5 text-end tabular-nums opacity-70"
          style={{ minWidth: colW, color: DIFF_TOKENS.muted }}
        >
          {lineNo ?? ''}
        </span>
        <span className="inline-block w-4 text-center font-medium" style={{ color: c.signColor }}>
          {c.sign}
        </span>
      </span>
      <DiffLineText line={line} runs={runs} wordBg={c.wordBg} wrap={wrap} />
    </div>
  )
}

/** Side-by-side (split) hunk body: aligned old/new columns with shared heights. */
export const SplitHunkRows = memo(function SplitHunkRows({ hunk, painted, digits, wrap }: {
  hunk: DiffHunk
  painted: PaintedSides
  digits: number
  wrap: boolean
}) {
  const rows = buildSplitRows(hunk.lines)
  return (
    <div>
      {rows.map((row, idx) => {
        if (row.kind === 'noNewline') return <NoNewlineRow key={idx} />
        return (
          <div key={idx} className="grid grid-cols-2 divide-x divide-border/60">
            <SplitCell
              line={row.left}
              side="left"
              runs={row.left ? painted.oldLines.get(row.left) : undefined}
              digits={digits}
              wrap={wrap}
            />
            <SplitCell
              line={row.right}
              side="right"
              runs={row.right ? painted.newLines.get(row.right) : undefined}
              digits={digits}
              wrap={wrap}
            />
          </div>
        )
      })}
    </div>
  )
})
