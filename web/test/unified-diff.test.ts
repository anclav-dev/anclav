/* Unit tests for the Veil/Pierre-style unified diff parser, word-level LCS
   diff, whitespace filter, split alignment, and syntax+word overlay. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import {
  buildSplitRows, computeWordDiff, diffStatBlocks, overlayWordMarks, parseUnifiedDiff, withoutWhitespaceChanges,
} from '../src/shared/lib/unified-diff.ts'

describe('unified-diff', () => {
  it('parses hunks, line numbers, context headers, and word-level diffs', () => {
    const patch = [
      '--- a/src/route.ts',
      '+++ b/src/route.ts',
      '@@ -10,4 +10,5 @@ export function route() {',
      '   const mode = "strict"',
      '-  return connect("127.0.0.1", 8080)',
      '+  return connect("10.0.0.1", 443)',
      '+  // hardened',
      ' }',
      '',
    ].join('\n')
    const parsed = parseUnifiedDiff(patch)
    assert.equal(parsed.added, 2)
    assert.equal(parsed.removed, 1)
    assert.equal(parsed.isNew, false)
    assert.equal(parsed.isDeleted, false)
    assert.equal(parsed.hunks.length, 1)
    const hunk = parsed.hunks[0]!
    assert.equal(hunk.context, 'export function route() {')
    assert.deepEqual(
      hunk.lines.map(l => [l.kind, l.oldNo, l.newNo]),
      [
        ['context', 10, 10],
        ['removed', 11, null],
        ['added', null, 11],
        ['added', null, 12],
        ['context', 12, 13],
      ],
    )
    const rem = hunk.lines[1]!
    const add = hunk.lines[2]!
    assert.ok(rem.segments?.some(s => s.changed && s.text.includes('127')))
    assert.ok(add.segments?.some(s => s.changed && s.text.includes('10')))
  })

  it('never treats body lines starting with --- or +++ as file headers', () => {
    const patch = [
      '--- a/file.txt',
      '+++ b/file.txt',
      '@@ -1 +1 @@',
      '--- old',
      '+++ new',
    ].join('\n')
    const parsed = parseUnifiedDiff(patch)
    assert.equal(parsed.removed, 1)
    assert.equal(parsed.added, 1)
    assert.equal(parsed.hunks[0]!.lines[0]!.text, '-- old')
    assert.equal(parsed.hunks[0]!.lines[1]!.text, '++ new')
  })

  it('filters whitespace-only changes while keeping real edits', () => {
    const patch = [
      '--- a/a.ts',
      '+++ b/a.ts',
      '@@ -1,3 +1,3 @@',
      '-  const x = 1',
      '+    const x = 1',
      '-const y = 2',
      '+const y = 3',
    ].join('\n')
    const filtered = withoutWhitespaceChanges(patch)
    const parsed = parseUnifiedDiff(filtered)
    assert.equal(parsed.added, 1)
    assert.equal(parsed.removed, 1)
    assert.equal(parsed.hunks[0]!.lines[0]!.kind, 'context')
  })

  it('aligns split rows cleanly for unequal removed/added blocks', () => {
    const parsed = parseUnifiedDiff('@@ -1,3 +1,4 @@\n ctx\n-old1\n+new1\n+new2\n end\n')
    const rows = buildSplitRows(parsed.hunks[0]!.lines)
    assert.equal(rows.length, 4)
    assert.equal(rows[0]!.kind === 'line' && rows[0]!.left?.text, 'ctx')
    assert.equal(rows[1]!.kind === 'line' && rows[1]!.left?.text, 'old1')
    assert.equal(rows[1]!.kind === 'line' && rows[1]!.right?.text, 'new1')
    assert.equal(rows[2]!.kind === 'line' && rows[2]!.left, null)
    assert.equal(rows[2]!.kind === 'line' && rows[2]!.right?.text, 'new2')
  })

  it('overlays word-level marks onto syntax runs without dropping scopes or characters', () => {
    const diff = computeWordDiff('const port = 8080', 'const port = 443')
    assert.ok(diff)
    const runs = [
      { text: 'const', scopes: ['keyword'] },
      { text: ' port = ', scopes: [] },
      { text: '443', scopes: ['number'] },
    ]
    const chunks = overlayWordMarks(runs, 'const port = 443', diff.newSegs)
    assert.equal(chunks.map(c => c.text).join(''), 'const port = 443')
    const numChunk = chunks.find(c => c.text === '443')
    assert.deepEqual(numChunk?.scopes, ['number'])
    assert.equal(numChunk?.changed, true)
  })

  it('marks whole words in Cyrillic and CJK lines, and code apart at its dots', () => {
    const changed = (segs: { text: string; changed: boolean }[]) => segs.filter(x => x.changed).map(x => x.text)
    const ru = computeWordDiff('Сохранить файл проекта', 'Сохранить папку проекта')
    assert.ok(ru)
    assert.deepEqual(changed(ru.oldSegs), ['файл'])
    assert.deepEqual(changed(ru.newSegs), ['папку'])
    const zh = computeWordDiff('我们保存文件到磁盘', '我们删除文件到磁盘')
    assert.ok(zh)
    assert.ok(changed(zh.newSegs).every(w => w.length < '我们删除文件到磁盘'.length), 'not the whole line')
    assert.equal(changed(zh.newSegs).join(''), '删除')
    const code = computeWordDiff('console.log(value)', 'console.warn(value)')
    assert.ok(code)
    assert.deepEqual(changed(code.newSegs), ['warn'])
  })

  it('bails early on huge minified lines and lines above the token cap without segmenting everything', () => {
    const originalSegment = Intl.Segmenter.prototype.segment
    let segmentCalls = 0
    let yielded = 0
    Intl.Segmenter.prototype.segment = function (input: string) {
      segmentCalls += 1
      const inner = originalSegment.call(this, input)
      return {
        containing: index => inner.containing(index),
        [Symbol.iterator]: function* () {
          for (const item of inner) {
            yielded += 1
            yield item
          }
        },
      }
    }
    try {
      const huge = 'const x=1;'.repeat(600)
      assert.equal(computeWordDiff(huge, `${huge}2`), null)
      assert.equal(segmentCalls, 0, 'huge lines skip Intl.Segmenter completely')

      const manyTokens = 'a '.repeat(200)
      assert.equal(computeWordDiff(manyTokens, `${manyTokens}b`), null)
      assert.equal(segmentCalls, 1, 'bails after the first line exceeds the token cap')
      assert.ok(yielded <= 181, `expected early stop at <=181 segments, got ${yielded}`)
    } finally {
      Intl.Segmenter.prototype.segment = originalSegment
    }
  })

  it('computes proportional 5-slot diffstat blocks', () => {
    assert.deepEqual(diffStatBlocks(0, 0), ['neutral', 'neutral', 'neutral', 'neutral', 'neutral'])
    assert.deepEqual(diffStatBlocks(1, 1), ['add', 'del', 'neutral', 'neutral', 'neutral'])
    assert.deepEqual(diffStatBlocks(10, 1), ['add', 'add', 'add', 'add', 'del'])
  })

  it('parses multi-file git diffs accurately without miscounting second file headers', () => {
    const patch = [
      'diff --git a/src/alpha.ts b/src/alpha.ts',
      'index 1111111..2222222 100644',
      '--- a/src/alpha.ts',
      '+++ b/src/alpha.ts',
      '@@ -1,3 +1,4 @@ export function alpha() {',
      ' const a = 1',
      '-const b = 2',
      '+const b = 20',
      '+const c = 30',
      ' return a + b',
      'diff --git a/src/beta.ts b/src/beta.ts',
      'index 3333333..4444444 100644',
      '--- a/src/beta.ts',
      '+++ b/src/beta.ts',
      '@@ -10,3 +10,2 @@ export function beta() {',
      ' const keep = true',
      '-  const indent = 1',
      '+    const indent = 1',
      '-const drop = false',
      '',
    ].join('\n')

    const parsed = parseUnifiedDiff(patch)
    assert.equal(parsed.hunks.length, 2)
    assert.equal(parsed.added, 3)
    assert.equal(parsed.removed, 3)
    assert.equal(parsed.isNew, false)
    assert.equal(parsed.isDeleted, false)

    assert.deepEqual(
      parsed.hunks[0]!.lines.map(l => [l.kind, l.oldNo, l.newNo, l.text]),
      [
        ['context', 1, 1, 'const a = 1'],
        ['removed', 2, null, 'const b = 2'],
        ['added', null, 2, 'const b = 20'],
        ['added', null, 3, 'const c = 30'],
        ['context', 3, 4, 'return a + b'],
      ],
    )
    assert.deepEqual(
      parsed.hunks[1]!.lines.map(l => [l.kind, l.oldNo, l.newNo, l.text]),
      [
        ['context', 10, 10, 'const keep = true'],
        ['removed', 11, null, '  const indent = 1'],
        ['added', null, 11, '    const indent = 1'],
        ['removed', 12, null, 'const drop = false'],
      ],
    )

    // Whitespace filter must preserve both files' headers and only collapse whitespace edits.
    const noWs = parseUnifiedDiff(withoutWhitespaceChanges(patch))
    assert.equal(noWs.hunks.length, 2)
    assert.equal(noWs.added, 2)
    assert.equal(noWs.removed, 2)
    assert.equal(noWs.hunks[1]!.lines[1]!.kind, 'context')
    assert.equal(noWs.hunks[1]!.lines[2]!.kind, 'removed')
    assert.equal(noWs.hunks[1]!.lines[2]!.text, 'const drop = false')
  })
})
