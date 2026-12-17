/* KPI micro-visualizations (`shared/ui/sparkline.tsx`): `ProportionBar`
   zero-total safety; `StatusSegments` capping and active counts. (Numbers
   over time are the shared `TimeChart`, `machine-history.test.ts`.) */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi } from './render.ts'
import {
  MAX_STATUS_SEGMENTS,
  ProportionBar,
  StatusSegments,
  proportionWidths,
  statusSegments,
} from '../src/shared/ui/sparkline.tsx'

describe('ProportionBar', () => {
  it('handles zero, negative, and non-finite totals safely', () => {
    assert.deepEqual(proportionWidths(0, 0), { primaryPct: 0, secondaryPct: 0 })
    assert.deepEqual(proportionWidths(-10, -5), { primaryPct: 0, secondaryPct: 0 })
    assert.deepEqual(proportionWidths(Number.NaN, Number.POSITIVE_INFINITY), { primaryPct: 0, secondaryPct: 0 })

    const { container } = renderUi(h(ProportionBar, { primary: 0, secondary: 0 }))
    const bar = container.querySelector('[data-slot="proportion-bar"]')
    assert.ok(bar)
    assert.equal(bar.getAttribute('aria-hidden'), 'true')
    assert.equal(bar.querySelectorAll('[data-segment]').length, 0)
  })

  it('renders proportional widths for single-sided and split values', () => {
    assert.deepEqual(proportionWidths(75, 25), { primaryPct: 75, secondaryPct: 25 })
    assert.deepEqual(proportionWidths(50, 0), { primaryPct: 100, secondaryPct: 0 })
    assert.deepEqual(proportionWidths(0, 50), { primaryPct: 0, secondaryPct: 100 })

    const { container } = renderUi(h(ProportionBar, { primary: 3, secondary: 1 }))
    const primary = container.querySelector('[data-segment="primary"]') as HTMLElement | null
    const secondary = container.querySelector('[data-segment="secondary"]') as HTMLElement | null
    assert.equal(primary?.style.width, '75%')
    assert.equal(secondary?.style.width, '25%')
  })
})

describe('StatusSegments', () => {
  it('computes exact active/total counts and caps large totals cleanly', () => {
    assert.deepEqual(statusSegments(0, 0), { count: 0, activeCount: 0 })
    assert.deepEqual(statusSegments(2, 5), { count: 5, activeCount: 2 })
    assert.deepEqual(statusSegments(9, 4), { count: 4, activeCount: 4 })
    assert.deepEqual(statusSegments(-2, 4), { count: 4, activeCount: 0 })

    // Capped at MAX_STATUS_SEGMENTS (16).
    assert.deepEqual(statusSegments(25, 50), { count: MAX_STATUS_SEGMENTS, activeCount: 8 })
    assert.deepEqual(statusSegments(1, 50), { count: MAX_STATUS_SEGMENTS, activeCount: 1 })
    assert.deepEqual(statusSegments(49, 50), { count: MAX_STATUS_SEGMENTS, activeCount: MAX_STATUS_SEGMENTS - 1 })
    assert.deepEqual(statusSegments(50, 50), { count: MAX_STATUS_SEGMENTS, activeCount: MAX_STATUS_SEGMENTS })
    assert.deepEqual(statusSegments(0, 50), { count: MAX_STATUS_SEGMENTS, activeCount: 0 })
  })

  it('renders empty track for zero total and capped pills for large counts', () => {
    const empty = renderUi(h(StatusSegments, { active: 0, total: 0 }))
    const emptyRoot = empty.container.querySelector('[data-slot="status-segments"]')
    assert.ok(emptyRoot)
    assert.equal(emptyRoot.getAttribute('aria-hidden'), 'true')
    assert.equal(emptyRoot.querySelectorAll('[data-active]').length, 0)

    const capped = renderUi(h(StatusSegments, { active: 10, total: 40 }))
    const pills = capped.container.querySelectorAll('[data-active]')
    const activePills = capped.container.querySelectorAll('[data-active="true"]')
    assert.equal(pills.length, MAX_STATUS_SEGMENTS)
    assert.equal(activePills.length, 4)
  })
})
