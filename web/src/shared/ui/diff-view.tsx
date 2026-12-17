/* Veil / `@pierre/diffs`-inspired unified & side-by-side diff viewer.
   Features syntax highlighting (`useHighlight` by file extension), word-level
   inline emphasis, 3px left change bars, dual tabular line gutters, 5-slot
   diffstat meter, whitespace filter, line wrap toggle, and full `<VisibleText />`
   safety against hidden Unicode characters. */
import {
  ArrowRightIcon, Columns2Icon, CopyIcon, PilcrowIcon, Rows3Icon, WrapTextIcon,
} from 'lucide-react'
import { useMemo, useState } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { codeLanguage } from '~/shared/lib/code-language'
import type { Run } from '~/shared/lib/highlight'
import {
  parseUnifiedDiff, withoutWhitespaceChanges, type DiffLine, type ParsedDiff,
} from '~/shared/lib/unified-diff'
import { useHighlight } from '~/shared/lib/use-highlight'
import { readStored, STORAGE_KEYS, writeStored } from '~/shared/storage'
import { Badge } from '~/shared/ui/badge'
import { IconButton } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import {
  DiffHunkDivider, DiffStatMeter, SplitHunkRows, UnifiedHunkRows, type PaintedSides,
} from '~/shared/ui/diff-view-rows'
import { showError } from '~/shared/ui/error-toast'
import { FileGlyph } from '~/shared/ui/file-glyph'
import { DIFF_TOKENS } from '~/shared/ui/syntax-theme'
import { showToast } from '~/shared/ui/toast'
import { Toggle } from '~/shared/ui/toggle'
import { Toggle as Segment, ToggleGroup } from '~/shared/ui/toggle-group'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { VisibleText } from '~/shared/ui/visible-text'

export type DiffLayout = 'unified' | 'split'

function readLayout(): DiffLayout {
  return readStored(STORAGE_KEYS.diffLayout) === 'split' ? 'split' : 'unified'
}

function readIgnoreWhitespace(): boolean {
  return readStored(STORAGE_KEYS.diffIgnoreWhitespace) === '1'
}

/** Collects old-side and new-side text from parsed hunks so highlight.js can
 *  colour multi-line syntax accurately for the target file's language. */
function useDiffHighlight(parsed: ParsedDiff, filePath: string): PaintedSides {
  const { oldRefs, oldText, newRefs, newText, firstLine } = useMemo(() => {
    const oRefs: DiffLine[] = []
    const nRefs: DiffLine[] = []
    for (const h of parsed.hunks) {
      for (const l of h.lines) {
        if (l.kind === 'context' || l.kind === 'removed') oRefs.push(l)
        if (l.kind === 'context' || l.kind === 'added') nRefs.push(l)
      }
    }
    return {
      oldRefs: oRefs,
      oldText: oRefs.map(l => l.text).join('\n'),
      newRefs: nRefs,
      newText: nRefs.map(l => l.text).join('\n'),
      firstLine: nRefs[0]?.text ?? oRefs[0]?.text ?? '',
    }
  }, [parsed])

  const fileName = filePath.split('/').at(-1) ?? filePath
  const lang = useMemo(() => {
    const detected = codeLanguage(fileName, firstLine)
    // A `.diff`/`.patch` file itself already has diff structure; don't re-apply diff grammar.
    return detected && detected.id !== 'diff' ? detected.id : null
  }, [fileName, firstLine])

  const oldPainted = useHighlight(oldText, oldRefs.length > 0 ? lang : null)
  const newPainted = useHighlight(newText, newRefs.length > 0 ? lang : null)

  return useMemo(() => {
    const oldLines = new Map<DiffLine, Run[] | undefined>()
    const newLines = new Map<DiffLine, Run[] | undefined>()
    if (oldPainted) oldRefs.forEach((l, i) => oldLines.set(l, oldPainted[i]))
    if (newPainted) newRefs.forEach((l, i) => newLines.set(l, newPainted[i]))
    return { oldLines, newLines }
  }, [oldRefs, newRefs, oldPainted, newPainted])
}

function maxLineDigits(parsed: ParsedDiff): number {
  let max = 1
  for (const h of parsed.hunks) {
    for (const l of h.lines) {
      if (l.oldNo !== null && l.oldNo > max) max = l.oldNo
      if (l.newNo !== null && l.newNo > max) max = l.newNo
    }
  }
  return Math.max(2, String(max).length)
}

export function DiffView({
  patch,
  path,
  fromSideLabel,
  toSideLabel,
  defaultWrap = true,
  showHeader = true,
  className,
}: {
  patch: string
  path: string
  /** Optional human labels for the two sides (e.g. «This computer» → «The machine»). */
  fromSideLabel?: string
  toSideLabel?: string
  /** Whether long lines wrap initially (defaults `true` so nothing hides off-screen). */
  defaultWrap?: boolean
  showHeader?: boolean
  className?: string
}) {
  const [layout, setLayout] = useState<DiffLayout>(readLayout)
  const [wrap, setWrap] = useState(defaultWrap)
  const [ignoreWs, setIgnoreWs] = useState(readIgnoreWhitespace)

  const effectivePatch = useMemo(
    () => (ignoreWs ? withoutWhitespaceChanges(patch) : patch),
    [patch, ignoreWs],
  )
  const parsed = useMemo(() => parseUnifiedDiff(effectivePatch), [effectivePatch])
  const painted = useDiffHighlight(parsed, path)
  const digits = useMemo(() => maxLineDigits(parsed), [parsed])
  const onlyWhitespace = ignoreWs && parsed.added === 0 && parsed.removed === 0 && parsed.hunks.length > 0

  const changeLayout = (next: DiffLayout) => {
    setLayout(next)
    writeStored(STORAGE_KEYS.diffLayout, next)
  }
  const toggleWs = (next: boolean) => {
    setIgnoreWs(next)
    writeStored(STORAGE_KEYS.diffIgnoreWhitespace, next ? '1' : '0')
  }
  const copyPatch = () => {
    clipboard.write(patch).then(() => showToast(t('Copied')), showError)
  }

  return (
    <div
      data-slot="diff-view"
      data-diff-layout={layout}
      className={cn(
        'flex min-h-0 flex-col overflow-hidden rounded-md border border-border/60',
        className,
      )}
      style={{ backgroundColor: DIFF_TOKENS.surface, color: DIFF_TOKENS.fg }}
    >
      {showHeader ? (
        <DiffHeader
          path={path}
          parsed={parsed}
          fromSideLabel={fromSideLabel}
          toSideLabel={toSideLabel}
          layout={layout}
          onLayout={changeLayout}
          wrap={wrap}
          onWrap={setWrap}
          ignoreWs={ignoreWs}
          onIgnoreWs={toggleWs}
          onCopy={copyPatch}
        />
      ) : null}

      {onlyWhitespace ? (
        <div className="px-4 py-6 text-center text-xs text-muted-foreground">
          {t('Only whitespace changed.')}
        </div>
      ) : (
        <div
          className="min-h-0 flex-1 overflow-auto font-mono text-xs [tab-size:4]"
          style={{ fontSize: 'var(--code-font-size, var(--text-xs))' }}
        >
          <div className={cn(!wrap && 'w-max min-w-full')}>
            {parsed.hunks.map((hunk, i) => (
              <div key={`${hunk.oldStart}:${hunk.newStart}:${i}`}>
                {hunk.oldCount > 0 || hunk.newCount > 0 || hunk.context ? (
                  <DiffHunkDivider hunk={hunk} first={i === 0} />
                ) : null}
                {layout === 'split' ? (
                  <SplitHunkRows hunk={hunk} painted={painted} digits={digits} wrap={wrap} />
                ) : (
                  <UnifiedHunkRows hunk={hunk} painted={painted} digits={digits} wrap={wrap} />
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}

function DiffHeader({
  path, parsed, fromSideLabel, toSideLabel, layout, onLayout, wrap, onWrap, ignoreWs, onIgnoreWs, onCopy,
}: {
  path: string
  parsed: ParsedDiff
  fromSideLabel?: string
  toSideLabel?: string
  layout: DiffLayout
  onLayout: (next: DiffLayout) => void
  wrap: boolean
  onWrap: (next: boolean) => void
  ignoreWs: boolean
  onIgnoreWs: (next: boolean) => void
  onCopy: () => void
}) {
  const fileName = path.split('/').at(-1) ?? path
  const statusLabel = parsed.isNew ? t('New') : parsed.isDeleted ? t('Deleted') : null
  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-border/60 bg-muted/40 px-3 py-1.5 text-xs">
      <FileGlyph name={fileName} />
      <span className="min-w-0 truncate font-mono text-foreground">
        <VisibleText text={path} />
      </span>
      {statusLabel ? <Badge size="sm" variant="outline">{statusLabel}</Badge> : null}
      {fromSideLabel && toSideLabel ? (
        <span className="hidden items-center gap-1 text-2xs text-muted-foreground sm:inline-flex">
          <span>{fromSideLabel}</span>
          <ArrowRightIcon aria-hidden className="size-2.5" />
          <span>{toSideLabel}</span>
        </span>
      ) : null}

      <div className="ms-auto flex shrink-0 items-center gap-2">
        <span className="inline-flex items-center gap-1.5 font-mono text-2xs tabular-nums">
          <span style={{ color: DIFF_TOKENS.addedBar }}>+{parsed.added}</span>
          <span style={{ color: DIFF_TOKENS.removedBar }}>−{parsed.removed}</span>
          <DiffStatMeter added={parsed.added} removed={parsed.removed} />
        </span>

        <ToggleGroup
          size="xs"
          aria-label={t('Diff layout')}
          value={[layout]}
          onValueChange={v => {
            const next = v[0]
            if (next === 'unified' || next === 'split') onLayout(next)
          }}
        >
          <Tooltip>
            <TooltipTrigger render={<Segment value="unified" aria-label={t('Stacked')} />}>
              <Rows3Icon aria-hidden className="size-3.5" />
            </TooltipTrigger>
            <TooltipPopup hint={t('Old and new lines one under the other')}>{t('Stacked')}</TooltipPopup>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger render={<Segment value="split" aria-label={t('Side by side')} />}>
              <Columns2Icon aria-hidden className="size-3.5" />
            </TooltipTrigger>
            <TooltipPopup hint={t('The old version on the left, the new on the right')}>{t('Side by side')}</TooltipPopup>
          </Tooltip>
        </ToggleGroup>

        <Tooltip>
          <TooltipTrigger
            render={
              <Toggle
                size="xs"
                variant="outline"
                pressed={wrap}
                onPressedChange={onWrap}
                aria-label={t('Wrap lines')}
              />
            }
          >
            <WrapTextIcon aria-hidden className="size-3.5" />
          </TooltipTrigger>
          <TooltipPopup hint={t('Break long lines to fit, instead of scrolling sideways')}>{t('Wrap lines')}</TooltipPopup>
        </Tooltip>

        <Tooltip>
          <TooltipTrigger
            render={
              <Toggle
                size="xs"
                variant="outline"
                pressed={ignoreWs}
                onPressedChange={onIgnoreWs}
                aria-label={t('Hide whitespace changes')}
              />
            }
          >
            <PilcrowIcon aria-hidden className="size-3.5" />
          </TooltipTrigger>
          <TooltipPopup hint={t('Ignore changes that are only spaces or line breaks')}>{t('Hide whitespace changes')}</TooltipPopup>
        </Tooltip>

        <IconButton label={t('Copy diff')} hint={t('Copy the whole change as text')} onClick={onCopy}>
          <CopyIcon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}
