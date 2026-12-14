/* The connection list: the same connection made again and again in a row is
   one line with its count. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { grouped } from '../src/features/profile/connection-groups.ts'

describe('connection rows', () => {
  it('shows the same connection made again and again in a row as one line with its count', () => {
    const refused = { host: 'statsig.anthropic.com', port: 443, bytes: 0, verdict: 'refused' as const, why: 'blockedByPreset' }
    const rows = [
      { ...refused, at: 6 }, { ...refused, at: 5 }, { ...refused, at: 4 },
      { at: 3, host: 'api.anthropic.com', port: 443, bytes: 10, verdict: 'allowed' as const },
      { at: 2, host: 'api.anthropic.com', port: 443, bytes: 5, verdict: 'allowed' as const },
      { ...refused, at: 1 },
    ]
    assert.deepEqual(grouped(rows).map(g => [g.row.at, g.row.host, g.count, g.row.bytes]), [
      [6, 'statsig.anthropic.com', 3, 0],
      [3, 'api.anthropic.com', 2, 15],
      [1, 'statsig.anthropic.com', 1, 0],
    ])
  })
})
