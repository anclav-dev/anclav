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

  it('computes proportional 5-slot diffstat blocks', () => {
    assert.deepEqual(diffStatBlocks(0, 0), ['neutral', 'neutral', 'neutral', 'neutral', 'neutral'])
    assert.deepEqual(diffStatBlocks(1, 1), ['add', 'del', 'neutral', 'neutral', 'neutral'])
    assert.deepEqual(diffStatBlocks(10, 1), ['add', 'add', 'add', 'add', 'del'])
  })
})
