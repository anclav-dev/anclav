/* High-variation readable short profile name generator (`name-generator.ts`). */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { NAME_ADJECTIVES, NAME_NOUNS, generateProfileName } from '../src/features/profiles/name-generator.ts'

describe('name-generator', () => {
  it('offers at least 4096 combinations and avoids case-insensitive collisions', () => {
    assert.ok(NAME_ADJECTIVES.length >= 64, 'at least 64 adjectives')
    assert.ok(NAME_NOUNS.length >= 64, 'at least 64 nouns')
    assert.ok(NAME_ADJECTIVES.length * NAME_NOUNS.length >= 4096)

    const drawn = new Set<string>()
    for (let i = 0; i < 40; i++) {
      const name = generateProfileName(drawn)
      assert.match(name, /^[a-z]+-[a-z]+$/)
      assert.equal(drawn.has(name), false)
      drawn.add(name)
    }

    // Colliding with deterministic RNG picks a non-colliding fallback.
    const first = generateProfileName([], () => 0)
    assert.equal(first, `${NAME_ADJECTIVES[0]}-${NAME_NOUNS[0]}`)
    const second = generateProfileName([first.toUpperCase()], () => 0)
    assert.notEqual(second, first)
  })
})
