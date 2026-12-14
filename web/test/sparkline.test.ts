/* KPI micro-visualizations (`shared/ui/sparkline.tsx`) and usage history ring
   buffer (`shared/lib/use-usage.ts`): SVG path generation for empty, single,
   flat, and varying series; `ProportionBar` zero-total safety; `StatusSegments`
   capping and active counts; bounded history updates. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi } from './render.ts'
import type { Usage } from '../src/shared/api-types.ts'
import {
  MAX_HISTORY,
  appendUsageHistory,
  toUsageSample,
  type UsageSample,
} from '../src/shared/lib/use-usage.ts'
import {
  MAX_STATUS_SEGMENTS,
  ProportionBar,
  SPARKLINE_HEIGHT,
  SPARKLINE_WIDTH,
  Sparkline,
  StatusSegments,
  buildSparklinePaths,
  proportionWidths,
  statusSegments,
} from '../src/shared/ui/sparkline.tsx'

describe('buildSparklinePaths', () => {
  it('draws a quiet flat bottom baseline for empty or all-zero series', () => {
    for (const input of [[], [0], [0, 0, 0], [-5, Number.NaN, Number.POSITIVE_INFINITY]]) {
      const result = buildSparklinePaths(input)
      assert.equal(result.idle, true)
      assert.equal(result.area, '')
      assert.equal(result.line, `M0,26.5 L${SPARKLINE_WIDTH},26.5`)
    }
  })

  it('draws a steady level line with area fill for single or flat positive series', () => {
    for (const input of [[12], [5, 5, 5], [0.4, 0.4]]) {
      const result = buildSparklinePaths(input)
      assert.equal(result.idle, false)
      assert.match(result.line, /^M0,\d+(?:\.\d+)? L120,\d+(?:\.\d+)?$/)
      assert.ok(result.area.startsWith(result.line))
      assert.ok(result.area.endsWith(`L${SPARKLINE_WIDTH},${SPARKLINE_HEIGHT} L0,${SPARKLINE_HEIGHT} Z`))
    }
  })

  it('draws a smooth cubic curve bounded inside the viewBox for varying series', () => {
    const result = buildSparklinePaths([0, 10, 5, 20])
    assert.equal(result.idle, false)
    assert.ok(result.line.startsWith('M0,26.5 '), `starts on baseline: ${result.line}`)
    assert.ok(result.line.includes(' C'), 'uses smooth cubic segments')
    assert.ok(result.line.endsWith(' 120,2'), `ends at padded peak: ${result.line}`)
    assert.ok(result.area.endsWith(`L${SPARKLINE_WIDTH},${SPARKLINE_HEIGHT} L0,${SPARKLINE_HEIGHT} Z`))

    // Every y-coordinate stays strictly within [2, 26.5] (zero Bezier overshoot).
    const pairs = [...result.line.matchAll(/(\d+(?:\.\d+)?),(\d+(?:\.\d+)?)/g)]
    assert.ok(pairs.length >= 4)
    for (const [, , yRaw] of pairs) {
      const y = Number(yRaw)
      assert.ok(y >= 2 && y <= 26.5, `y=${y} out of bounds`)
    }
  })
})

describe('Sparkline component', () => {
  it('renders a decorative currentColor SVG with tone variants and unique gradient IDs', () => {
    const { container } = renderUi(
      h('div', null,
        h(Sparkline, { values: [1, 4, 2, 8], tone: 'accent' }),
        h(Sparkline, { values: [], tone: 'muted' }),
      ),
    )
    const svgs = container.querySelectorAll('svg[data-slot="sparkline"]')
    assert.equal(svgs.length, 2)

    const [activeSvg, idleSvg] = svgs
    assert.equal(activeSvg.getAttribute('aria-hidden'), 'true')
    assert.equal(activeSvg.getAttribute('viewBox'), `0 0 ${SPARKLINE_WIDTH} ${SPARKLINE_HEIGHT}`)
    assert.equal(activeSvg.getAttribute('preserveAspectRatio'), 'none')
    assert.ok(activeSvg.getAttribute('class')?.includes('text-primary/70'))
    assert.ok(idleSvg.getAttribute('class')?.includes('text-foreground/32'))
    assert.equal(activeSvg.querySelectorAll('path').length, 2, 'area + stroke path')

    const gradA = activeSvg.querySelector('linearGradient')
    const gradB = idleSvg.querySelector('linearGradient')
    assert.ok(gradA?.id && gradB?.id)
    assert.notEqual(gradA.id, gradB.id, 'distinct gradient ids per instance')
    for (const stop of activeSvg.querySelectorAll('stop')) {
      assert.equal(stop.getAttribute('stop-color'), 'currentColor')
    }

    assert.equal(idleSvg.querySelectorAll('path').length, 1, 'idle renders baseline only')
  })
})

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

describe('usage history ring buffer', () => {
  it('projects Usage snapshots and caps history at MAX_HISTORY', () => {
    const usage: Usage = {
      machines: {
        a: { memory: 300, cpu: 4.5 },
        b: { memory: 200 },
      },
      app: { memory: 120, cpu: 1.5 },
      total: { memory: 620, cpu: 6 },
    }
    assert.deepEqual(toUsageSample(usage), {
      machineCpu: 4.5,
      machineMem: 500,
      appCpu: 1.5,
      appMem: 120,
    })

    let ring: UsageSample[] = []
    for (let i = 1; i <= MAX_HISTORY + 6; i++) {
      ring = appendUsageHistory(ring, { machineCpu: i, machineMem: i * 10, appCpu: i * 0.1, appMem: i * 5 })
    }
    assert.equal(ring.length, MAX_HISTORY)
    assert.equal(ring[0].machineCpu, 7, 'oldest entries evicted')
    assert.equal(ring[ring.length - 1].machineCpu, MAX_HISTORY + 6, 'newest kept last')
  })

  it('sanitizes NaN, Infinity, and negative values in toUsageSample', () => {
    const dirty: Usage = {
      machines: {
        bad: { memory: -100, cpu: Number.NaN },
        inf: { memory: Number.POSITIVE_INFINITY, cpu: Number.NEGATIVE_INFINITY },
        good: { memory: 256, cpu: 3.2 },
      },
      app: { memory: Number.NaN, cpu: -2 },
      total: { memory: 256, cpu: 3.2 },
    }
    assert.deepEqual(toUsageSample(dirty), {
      machineCpu: 3.2,
      machineMem: 256,
      appCpu: 0,
      appMem: 0,
    })
  })

  it('handles zero, negative, non-finite, and fractional max in appendUsageHistory', () => {
    const sample = (n: number): UsageSample => ({ machineCpu: n, machineMem: n, appCpu: n, appMem: n })
    const seed = [sample(1), sample(2), sample(3)]

    assert.deepEqual(appendUsageHistory(seed, sample(4), 0), [])
    assert.deepEqual(appendUsageHistory(seed, sample(4), -5), [])
    assert.deepEqual(appendUsageHistory(seed, sample(4), 0.9), [])

    const fractional = appendUsageHistory(seed, sample(4), 2.9)
    assert.deepEqual(fractional.map(s => s.machineCpu), [3, 4])

    const nanCap = appendUsageHistory(seed, sample(4), Number.NaN)
    assert.deepEqual(nanCap.map(s => s.machineCpu), [1, 2, 3, 4])

    let infRing: UsageSample[] = []
    for (let i = 1; i <= MAX_HISTORY + 3; i++) {
      infRing = appendUsageHistory(infRing, sample(i), Number.POSITIVE_INFINITY)
    }
    assert.equal(infRing.length, MAX_HISTORY)
    assert.equal(infRing[0].machineCpu, 4)
  })
})
