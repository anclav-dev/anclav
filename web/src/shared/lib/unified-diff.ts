/* Unified diff parser, whitespace filter, word-level LCS diff, and split-row
   builder for the Veil/Pierre-style DiffView. Pure TypeScript, zero DOM,
   safe against adversarial diff lines (body lines starting with `---`/`+++`
   are never mistaken for file headers). */
import type { Run } from './highlight'

export type WordSegment = { text: string; changed: boolean }

export type DiffLineKind = 'context' | 'added' | 'removed' | 'noNewline'

export type DiffLine = {
  kind: DiffLineKind
  oldNo: number | null
  newNo: number | null
  /** Line content without the leading `+` / `-` / ` ` diff sigil. */
  text: string
  /** Optional word-level diff segments when paired with an adjacent change. */
  segments?: WordSegment[]
}

export type DiffHunk = {
  oldStart: number
  oldCount: number
  newStart: number
  newCount: number
  /** Optional function/section context after the second `@@`. */
  context: string
  lines: DiffLine[]
}

export type ParsedDiff = {
  fromLabel: string | null
  toLabel: string | null
  hunks: DiffHunk[]
  added: number
  removed: number
  isNew: boolean
  isDeleted: boolean
}

export type SplitRow =
  | { kind: 'line'; left: DiffLine | null; right: DiffLine | null }
  | { kind: 'noNewline'; text: string }

const HUNK_RE = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(?:\s?(.*))?$/
/** Guard against quadratic LCS and slow main-thread segmentation on huge or minified lines. */
const MAX_WORD_TOKENS = 180
const MAX_WORD_DIFF_CHARS = 4096

const stripSpace = (line: string) => line.replace(/\s+/g, '')

let wordSegmenter: Intl.Segmenter | null = null

/** Pieces of a word the segmenter keeps whole but code reads apart: letters,
 *  digits and `_` runs, the marks between them one by one (`console.log`,
 *  `a:b`). */
const WORD_PART_RE = /[\p{L}\p{M}\p{N}_]+|[^\p{L}\p{M}\p{N}_]/gu

/** A line as the words of its own language: Cyrillic, CJK (by dictionary) and
 *  Latin words whole, runs of spaces whole, every other mark alone. Stops early
 *  and returns `null` when the line is empty or exceeds the word-diff bounds. */
function wordTokens(text: string): string[] | null {
  if (text.length === 0 || text.length > MAX_WORD_DIFF_CHARS) return null
  wordSegmenter ??= new Intl.Segmenter(undefined, { granularity: 'word' })
  const out: string[] = []
  for (const { segment } of wordSegmenter.segment(text)) {
    if (/^\s+$/u.test(segment)) {
      out.push(segment)
    } else {
      const parts = segment.match(WORD_PART_RE)
      if (parts) out.push(...parts)
    }
    if (out.length > MAX_WORD_TOKENS) return null
  }
  return out.length === 0 ? null : out
}

function isGitMetaLine(line: string): boolean {
  return line.startsWith('diff --git ')
    || line.startsWith('index ')
    || line.startsWith('new file mode ')
    || line.startsWith('deleted file mode ')
    || line.startsWith('old mode ')
    || line.startsWith('new mode ')
    || line.startsWith('similarity index ')
    || line.startsWith('dissimilarity index ')
    || line.startsWith('rename from ')
    || line.startsWith('rename to ')
    || line.startsWith('copy from ')
    || line.startsWith('copy to ')
}

/** Converts paired `-`/`+` blocks that differ only in whitespace into context
 *  lines, matching Veil's `withoutWhitespaceChanges`. */
export function withoutWhitespaceChanges(patch: string): string {
  const lines = patch.split('\n')
  const out: string[] = []
  let i = 0
  let inBody = false
  while (i < lines.length) {
    const line = lines[i]!
    if (line.startsWith('diff --git ')) {
      inBody = false
      out.push(line)
      i += 1
      continue
    }
    if (!inBody && (line.startsWith('--- ') || line.startsWith('+++ ') || line.startsWith('diff ') || isGitMetaLine(line))) {
      out.push(line)
      i += 1
      continue
    }
    if (HUNK_RE.test(line)) {
      inBody = true
      out.push(line)
      i += 1
      continue
    }
    if (line.startsWith('-') && (inBody || !line.startsWith('--- '))) {
      inBody = true
      const minus: string[] = []
      while (
        i < lines.length
        && lines[i]!.startsWith('-')
        && !(lines[i]!.startsWith('--- ') && (i === 0 || isGitMetaLine(lines[i - 1]!)))
      ) {
        minus.push(lines[i++]!)
      }
      const plus: string[] = []
      while (i < lines.length && lines[i]!.startsWith('+')) {
        plus.push(lines[i++]!)
      }
      if (minus.length > 0 && minus.length === plus.length
        && minus.every((m, k) => stripSpace(m.slice(1)) === stripSpace(plus[k]!.slice(1)))) {
        for (const p of plus) out.push(` ${p.slice(1)}`)
      } else {
        out.push(...minus, ...plus)
      }
      continue
    }
    if (line.startsWith('+') || line.startsWith(' ')) inBody = true
    out.push(line)
    i += 1
  }
  return out.join('\n')
}

/** Word-level LCS diff between one removed and one added line. Returns `null`
 *  when the lines are too long or too dissimilar (< 28% shared characters). */
export function computeWordDiff(oldText: string, newText: string): { oldSegs: WordSegment[]; newSegs: WordSegment[] } | null {
  if (oldText.length === 0 || newText.length === 0
    || oldText.length > MAX_WORD_DIFF_CHARS || newText.length > MAX_WORD_DIFF_CHARS) return null
  const a = wordTokens(oldText)
  if (!a) return null
  const b = wordTokens(newText)
  if (!b) return null

  const n = a.length
  const m = b.length
  const dp = new Uint16Array((n + 1) * (m + 1))
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i * (m + 1) + j] = a[i] === b[j]
        ? dp[(i + 1) * (m + 1) + (j + 1)]! + 1
        : Math.max(dp[(i + 1) * (m + 1) + j]!, dp[i * (m + 1) + (j + 1)]!)
    }
  }

  const oldSegs: WordSegment[] = []
  const newSegs: WordSegment[] = []
  const push = (list: WordSegment[], text: string, changed: boolean) => {
    const last = list.at(-1)
    if (last && last.changed === changed) last.text += text
    else list.push({ text, changed })
  }

  let sharedChars = 0
  let i = 0
  let j = 0
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      sharedChars += a[i]!.length
      push(oldSegs, a[i]!, false)
      push(newSegs, b[j]!, false)
      i += 1
      j += 1
    } else if (dp[(i + 1) * (m + 1) + j]! >= dp[i * (m + 1) + (j + 1)]!) {
      push(oldSegs, a[i++]!, true)
    } else {
      push(newSegs, b[j++]!, true)
    }
  }
  while (i < n) push(oldSegs, a[i++]!, true)
  while (j < m) push(newSegs, b[j++]!, true)

  const totalChars = Math.max(oldText.length, newText.length, 1)
  if (sharedChars / totalChars < 0.28) return null
  return { oldSegs, newSegs }
}

/** Attaches word-level segments to adjacent removed/added blocks within a hunk. */
function annotateWordDiffs(lines: DiffLine[]) {
  let i = 0
  while (i < lines.length) {
    if (lines[i]!.kind !== 'removed') { i += 1; continue }
    const remStart = i
    while (i < lines.length && lines[i]!.kind === 'removed') i += 1
    const remEnd = i
    const addStart = i
    while (i < lines.length && lines[i]!.kind === 'added') i += 1
    const addEnd = i
    const pairs = Math.min(remEnd - remStart, addEnd - addStart)
    for (let k = 0; k < pairs; k++) {
      const rem = lines[remStart + k]!
      const add = lines[addStart + k]!
      const diff = computeWordDiff(rem.text, add.text)
      if (diff) {
        rem.segments = diff.oldSegs
        add.segments = diff.newSegs
      }
    }
  }
}

/** Parses a unified diff string into hunks with line numbers and word diffs. */
export function parseUnifiedDiff(raw: string): ParsedDiff {
  const cleaned = raw.replace(/\r\n/g, '\n').replace(/\n$/, '')
  const rawLines = cleaned ? cleaned.split('\n') : []
  let fromLabel: string | null = null
  let toLabel: string | null = null
  const hunks: DiffHunk[] = []
  let current: DiffHunk | null = null
  let oldNo = 1
  let newNo = 1
  let added = 0
  let removed = 0
  let inBody = false
  let fileHasFrom = false
  let fileHasTo = false
  let fileCount = 0

  const ensureHunk = () => {
    if (!current) {
      current = { oldStart: 1, oldCount: 0, newStart: 1, newCount: 0, context: '', lines: [] }
      hunks.push(current)
    }
    return current
  }

  for (let i = 0; i < rawLines.length; i++) {
    const line = rawLines[i]!
    if (line.startsWith('diff --git ')) {
      inBody = false
      fileHasFrom = false
      fileHasTo = false
      current = null
      fileCount += 1
      continue
    }
    if (!inBody && isGitMetaLine(line)) {
      continue
    }
    if (!inBody && !fileHasFrom && line.startsWith('--- ')) {
      fileHasFrom = true
      if (fromLabel === null) fromLabel = line.slice(4)
      continue
    }
    if (!inBody && !fileHasTo && line.startsWith('+++ ')) {
      fileHasTo = true
      if (toLabel === null) toLabel = line.slice(4)
      continue
    }
    const hunkMatch = HUNK_RE.exec(line)
    if (hunkMatch) {
      inBody = true
      oldNo = Number(hunkMatch[1])
      newNo = Number(hunkMatch[3])
      current = {
        oldStart: oldNo,
        oldCount: hunkMatch[2] === undefined ? 1 : Number(hunkMatch[2]),
        newStart: newNo,
        newCount: hunkMatch[4] === undefined ? 1 : Number(hunkMatch[4]),
        context: (hunkMatch[5] ?? '').trim(),
        lines: [],
      }
      hunks.push(current)
      continue
    }
    inBody = true
    const hunk = ensureHunk()
    if (line.startsWith('\\')) {
      hunk.lines.push({ kind: 'noNewline', oldNo: null, newNo: null, text: line.slice(1).trim() })
    } else if (line.startsWith('+')) {
      added += 1
      hunk.lines.push({ kind: 'added', oldNo: null, newNo: newNo++, text: line.slice(1) })
    } else if (line.startsWith('-')) {
      removed += 1
      hunk.lines.push({ kind: 'removed', oldNo: oldNo++, newNo: null, text: line.slice(1) })
    } else {
      const text = line.startsWith(' ') ? line.slice(1) : line
      hunk.lines.push({ kind: 'context', oldNo: oldNo++, newNo: newNo++, text })
    }
  }

  for (const hunk of hunks) annotateWordDiffs(hunk.lines)

  const isNew = fileCount <= 1
    && (fromLabel === '/dev/null' || (removed === 0 && hunks.length > 0 && hunks[0]!.oldStart === 0 && hunks[0]!.oldCount === 0))
  const isDeleted = fileCount <= 1
    && (toLabel === '/dev/null' || (added === 0 && hunks.length > 0 && hunks[0]!.newStart === 0 && hunks[0]!.newCount === 0))
  return { fromLabel, toLabel, hunks, added, removed, isNew, isDeleted }
}

/** Converts a hunk's lines into aligned left/right pairs for Side-by-side mode. */
export function buildSplitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = []
  let i = 0
  while (i < lines.length) {
    const line = lines[i]!
    if (line.kind === 'context') {
      rows.push({ kind: 'line', left: line, right: line })
      i += 1
    } else if (line.kind === 'noNewline') {
      rows.push({ kind: 'noNewline', text: line.text })
      i += 1
    } else {
      const removed: DiffLine[] = []
      const added: DiffLine[] = []
      while (i < lines.length && lines[i]!.kind === 'removed') removed.push(lines[i++]!)
      while (i < lines.length && lines[i]!.kind === 'added') added.push(lines[i++]!)
      const count = Math.max(removed.length, added.length)
      for (let k = 0; k < count; k++) {
        rows.push({ kind: 'line', left: removed[k] ?? null, right: added[k] ?? null })
      }
    }
  }
  return rows
}

export type HighlightedChunk = { text: string; scopes: string[]; changed: boolean }

/** Intersects syntax-highlighted `Run[]` with word-level `WordSegment[]` so
 *  syntax colours stay intact inside word-level change highlights. */
export function overlayWordMarks(runs: Run[] | undefined, text: string, segments?: WordSegment[]): HighlightedChunk[] {
  const baseRuns: Run[] = runs && runs.length > 0 ? runs : [{ text, scopes: [] }]
  if (!segments || segments.length === 0) {
    return baseRuns.map(r => ({ text: r.text, scopes: r.scopes, changed: false }))
  }
  const out: HighlightedChunk[] = []
  let rIdx = 0
  let rOff = 0
  let sIdx = 0
  let sOff = 0
  while (rIdx < baseRuns.length && sIdx < segments.length) {
    const run = baseRuns[rIdx]!
    const seg = segments[sIdx]!
    const rRem = run.text.length - rOff
    const sRem = seg.text.length - sOff
    const take = Math.min(rRem, sRem)
    if (take > 0) {
      out.push({ text: run.text.slice(rOff, rOff + take), scopes: run.scopes, changed: seg.changed })
    }
    rOff += take
    sOff += take
    if (rOff >= run.text.length) { rIdx += 1; rOff = 0 }
    if (sOff >= seg.text.length) { sIdx += 1; sOff = 0 }
  }
  while (rIdx < baseRuns.length) {
    const run = baseRuns[rIdx]!
    if (rOff < run.text.length) out.push({ text: run.text.slice(rOff), scopes: run.scopes, changed: false })
    rIdx += 1
    rOff = 0
  }
  return out
}

/** 5-slot GitHub/Veil-style proportional diffstat blocks (`'add' | 'del' | 'neutral'`). */
export function diffStatBlocks(added: number, removed: number, slots = 5): ('add' | 'del' | 'neutral')[] {
  const total = added + removed
  if (total === 0) return Array.from({ length: slots }, () => 'neutral')
  const filled = Math.min(slots, total)
  let addSlots = Math.round((added / total) * filled)
  if (added > 0 && addSlots === 0) addSlots = 1
  if (removed > 0 && addSlots === filled && filled > 1) addSlots = filled - 1
  const delSlots = filled - addSlots
  const out: ('add' | 'del' | 'neutral')[] = []
  for (let i = 0; i < addSlots; i++) out.push('add')
  for (let i = 0; i < delSlots; i++) out.push('del')
  while (out.length < slots) out.push('neutral')
  return out
}
