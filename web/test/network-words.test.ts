/* Every code the network gives a refusal or a failure (`crates/net/src/why.rs`,
   `policy.rs`) has words on the page: none reaches the person as a bare code
   or as the system's English. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'

import { describe as coreWords } from '../src/shared/core-errors.ts'
import { exitDownWords, whyWords } from '../src/shared/network-words.ts'

const NET = new URL('../../crates/net/src/', import.meta.url)

function codes(file: string, fn: string): string[] {
  const text = readFileSync(new URL(file, NET), 'utf8')
  const body = text.slice(text.indexOf(`fn ${fn}(`))
  const end = body.indexOf('\n    }\n')
  return [...body.slice(0, end).matchAll(/=> "([a-zA-Z]+)"/g)].map(m => m[1])
}

describe('network words', () => {
  it('words every code the network sends', () => {
    const all = [...codes('why.rs', 'code'), ...codes('policy.rs', 'code')]
    assert.ok(all.length > 20, `found ${all.length} codes`)
    for (const code of all) assert.notEqual(whyWords(code, 'Claude Code'), '', code)
    assert.equal(whyWords('blockedByPreset', 'Codex CLI'), 'Blocked by the Codex CLI preset')
    assert.equal(whyWords('unknown'), '', 'an older machine says no more than its verdict')
  })

  it('an exit down for a reason without words says the verdict alone, wherever it shows', () => {
    assert.equal(exitDownWords('unknown'), 'The exit does not connect.')
    assert.equal(coreWords('exitDown', { why: 'unknown' }), 'The exit does not connect.')
    assert.equal(coreWords('exitDown', {}), 'The exit does not connect.')
    assert.equal(coreWords('exitDown', { why: 'proxyTimedOut' }), 'The exit does not connect: The proxy does not answer')
  })
})
