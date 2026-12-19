/* The charts of a machine's use over time: the app keeps 15 minutes of it
   (`api.usageHistory`), the shared `TimeChart` lays the last 5 minutes into
   columns — the highest per column for the processor, the latest for memory —
   and the memory popover shows the kept past at once, then moves on live. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { historyPoints, KEPT_MS, machineMemoryShare, machinesSum, useKeptHistory, withReading } from '../src/shared/kept-history.ts'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { MemoryFact } from '../src/app/TopBarMemoryFact.tsx'
import { api } from '../src/shared/api.ts'
import { machineCpuShare } from '../src/shared/cpu-share.ts'
import {
  binaryCeil, buildChartPaths, CHART_COLUMNS, CHART_SPAN_MS, chartColumns, chartCurvePoints, niceCeil,
} from '../src/shared/time-chart-model.ts'
import { TimeChart } from '../src/shared/ui/time-chart.tsx'

const hardware = { cpu: 'Neoverse-N1', cores: 2, memoryMib: 4096 }
const GIB = 1024 * 1024 * 1024
const savedHistory = api.usageHistory
const savedUsage = api.usage
afterEach(() => { api.usageHistory = savedHistory; api.usage = savedUsage })

describe('time chart columns', () => {
  it('shows the last 5 minutes in 150 columns: the highest per column for a load, the latest for a level', () => {
    assert.equal(CHART_SPAN_MS, 300_000)
    const now = 1_000_000
    const points = [
      { at: now - 400_000, value: 0.9 }, // older than the span
      { at: now - 1500, value: 0.2 },
      { at: now - 500, value: 0.6 },
      { at: now - 100, value: 0.4 },
    ]
    const max = chartColumns(points, { now, value: 'max' })
    assert.equal(max.length, CHART_COLUMNS)
    assert.equal(max.at(-1), 0.6, 'the highest in the newest column')
    assert.equal(chartColumns(points, { now, value: 'last' }).at(-1), 0.4, 'the latest in it')
    assert.equal(max.filter(v => v !== null).length, 1, 'what is older than the span is not drawn')
    const idle = chartColumns([{ at: now - 3000, value: 0 }, { at: now, value: 0 }], { now })
    assert.equal(idle.filter(v => v === 0).length, 2, 'none running: zero bars, kept and live alike, not gaps')
  })

  it('rounds decimal and binary chart scale tops cleanly', () => {
    assert.equal(niceCeil(0), 0)
    assert.equal(niceCeil(5), 5)
    assert.equal(niceCeil(5.1), 10)
    assert.equal(niceCeil(12), 20)
    assert.equal(niceCeil(21), 50)
    assert.equal(binaryCeil(0), 0)
    assert.equal(binaryCeil(256), 256)
    assert.equal(binaryCeil(257), 512)
  })

  it('builds 100%-width smooth monotone paths for 0, 1, few, and dense samples without overshoot', () => {
    const now = 1_000_000
    assert.deepEqual(chartCurvePoints([], { now }), [])
    assert.deepEqual(
      chartCurvePoints([{ at: now - 1000, value: 0.4 }], { now }),
      [{ x: 0, y: 0.4 }, { x: 1, y: 0.4 }],
      'a single sample spans 100% width as a flat line',
    )

    // Few initial samples in the last 6 seconds still fill [0, 1] with no left gap.
    const few = chartCurvePoints([
      { at: now - 6000, value: 0.1 },
      { at: now - 3000, value: 0.5 },
      { at: now, value: 0.3 },
    ], { now })
    assert.equal(few[0]?.x, 0)
    assert.equal(few.at(-1)?.x, 1)
    assert.equal(few.length, 3)

    // Dense series (> columns) reduces via max/last and still spans [0, 1].
    const dense = Array.from({ length: 300 }, (_, i) => ({
      at: now - (300 - i) * 1000,
      value: (i % 10) / 10,
    }))
    const reducedMax = chartCurvePoints(dense, { now, columns: 60, value: 'max' })
    const reducedLast = chartCurvePoints(dense, { now, columns: 60, value: 'last' })
    assert.ok(reducedMax.length <= 60 && reducedMax.length >= 2)
    assert.equal(reducedMax[0]?.x, 0)
    assert.equal(reducedMax.at(-1)?.x, 1)
    assert.notDeepEqual(reducedMax, reducedLast)

    // Monotone cubic spline never overshoots outside [padTop, baselineY] on sharp steps.
    const stepSamples = [
      { x: 0, y: 0 },
      { x: 0.25, y: 0 },
      { x: 0.5, y: 1 },
      { x: 0.75, y: 1 },
      { x: 1, y: 0 },
    ]
    const paths = buildChartPaths(stepSamples, { width: 100, height: 56, padTop: 3, padBottom: 3 })
    assert.equal(paths.hasSamples, true)
    assert.ok(paths.line.startsWith('M 0 53'))
    assert.ok(paths.line.includes(' C '), 'uses smooth cubic Bezier segments')
    assert.ok(paths.area.endsWith('L 100 53 L 0 53 Z'))
    const nums = [...paths.line.matchAll(/-?\d+(?:\.\d+)?/g)].map(m => Number(m[0]))
    for (let i = 1; i < nums.length; i += 2) {
      assert.ok(nums[i] >= 3 && nums[i] <= 53, `y=${nums[i]} must stay clamped in [3, 53]`)
    }
  })

  it('renders baseline-only when empty and smooth curve, unique gradients, and end dot when populated', () => {
    const now = 1_000_000
    const empty = renderUi(h(TimeChart, { points: [], now, label: 'Empty chart' }))
    const emptyFig = empty.getByRole('img', { name: 'Empty chart' })
    assert.equal(emptyFig.getAttribute('data-has-samples'), 'false')
    assert.ok(emptyFig.querySelector('[data-chart-baseline]'))
    assert.equal(emptyFig.querySelector('[data-chart-line]'), null)
    assert.equal(emptyFig.querySelector('[data-chart-dot]'), null)
    empty.unmount()

    const pair = renderUi(h('div', null,
      h(TimeChart, { points: [{ at: now - 2000, value: 0.5 }], now, size: 'sm', label: 'Single point' }),
      h(TimeChart, {
        points: [
          { at: now - 6000, value: 0.2 },
          { at: now - 2000, value: 0.8 },
          { at: now, value: 0.6 },
        ],
        now,
        size: 'md',
        label: 'Few points',
      }),
    ))
    const single = pair.getByRole('img', { name: 'Single point' })
    const few = pair.getByRole('img', { name: 'Few points' })
    assert.equal(single.querySelector('[data-chart-line]')?.getAttribute('d'), 'M 0 14 L 100 14')
    assert.ok(single.querySelector('[data-chart-dot]'))
    assert.ok(few.querySelector('[data-chart-line]')?.getAttribute('d')?.includes(' C '))
    assert.equal(few.querySelector('[data-chart-line]')?.getAttribute('vector-effect'), 'non-scaling-stroke')
    const gradIds = [...pair.container.querySelectorAll('linearGradient')].map(el => el.getAttribute('id'))
    assert.equal(gradIds.length, 2)
    assert.notEqual(gradIds[0], gradIds[1], 'multiple charts on the same page use unique gradient IDs')
    pair.unmount()
  })
})

describe('machine history', () => {
  it('reads shares of what the machine has, and adds a live reading only when newer', () => {
    assert.equal(machineCpuShare(12.5, 2, 8), 0.5, '12.5 % of 8 cores is half of 2 cores')
    assert.equal(machineCpuShare(30, 2, 0), 0.3, 'the computer\'s cores unknown: the meter\'s share as it is')
    assert.equal(machineMemoryShare(2 * GIB, hardware), 0.5)
    const kept = [{ at: 1000, memory: GIB }, { at: 3000, cpu: 25, memory: 2 * GIB }]
    const points = historyPoints(kept, hardware, 4)
    assert.deepEqual(points.cpu, [{ at: 3000, value: 0.5 }], 'no processor share on the first reading')
    assert.deepEqual(points.memory.map(p => p.value), [0.25, 0.5])
    assert.equal(withReading(kept, { memory: GIB }, 2000).length, 2, 'not newer: not added')
    assert.equal(withReading(kept, { memory: GIB }, 4000).length, 3)
    assert.deepEqual(withReading(kept, { memory: GIB }, 3000 + KEPT_MS + 1).map(s => s.at), [3000 + KEPT_MS + 1],
      'a popover left open keeps only the last 15 minutes')
  })

  it('shows the kept past the moment the popover opens', async () => {
    const now = Date.now()
    api.usageHistory = async () => Array.from({ length: 120 }, (_, i) => ({ at: now - (120 - i) * 2000, cpu: 10, memory: 2 * GIB }))
    renderUi(h(MemoryFact, { profileId: 'p-hist', use: { memory: 2 * GIB, cpu: 10, up: 600 }, hardware, hostCores: 8 }))
    await userClick(screen.getByRole('button', { name: /^Memory: / }))
    const chart = await waitFor(() => {
      const el = screen.getByRole('img', { name: 'Memory over the last 5 minutes' })
      assert.equal(el.getAttribute('data-has-samples'), 'true')
      assert.ok(el.querySelector('[data-chart-line]')?.getAttribute('d')?.includes(' C '), 'four minutes of smooth curve, not an empty chart')
      assert.ok(el.querySelector('[data-chart-area]'))
      assert.ok(el.querySelector('[data-chart-dot]'))
      return el
    })
    assert.ok(chart)
    assert.equal(screen.getAllByText('Last 5 minutes').length, 2, 'each chart says the span it shows')
  })

  it('adds up all running machines as the app keeps their sum', () => {
    const usage = { app: { memory: 1 }, total: { memory: 1 }, machines: { a: { memory: GIB, cpu: 3 }, b: { memory: 2 * GIB } } }
    assert.deepEqual(machinesSum(usage), { memory: 3 * GIB, cpu: 3 })
    assert.deepEqual(machinesSum({ ...usage, machines: {} }), { memory: 0, cpu: 0 }, 'none running: zero, not unknown')
    assert.equal(machinesSum({ ...usage, machines: { b: { memory: GIB } } }).cpu, undefined)
  })

  it('draws the Overview\'s CPU and RAM cards from the kept 5 minutes of all machines', async () => {
    const now = Date.now()
    const asked: (string | null)[] = []
    api.usageHistory = async id => {
      asked.push(id)
      return Array.from({ length: 120 }, (_, i) => ({ at: now - (120 - i) * 2000, cpu: 4, memory: GIB }))
    }
    api.usage = async () => ({ app: { memory: 1 }, total: { memory: 1 }, machines: {} })
    renderUi(h(OverviewPage, { onOpen: () => {}, onNew: () => {}, onSwitcher: () => {}, onSetupImage: () => {} }))
    await waitFor(() => {
      const cpu = screen.getByRole('img', { name: 'Processor over the last 5 minutes' })
      assert.equal(cpu.getAttribute('data-has-samples'), 'true')
      assert.ok(cpu.querySelector('[data-chart-line]')?.getAttribute('d')?.includes(' C '), 'the past minutes show at once')
      assert.ok(cpu.querySelector('[data-chart-area]'))
    })
    assert.ok(screen.getByRole('img', { name: 'Memory over the last 5 minutes' }))
    assert.ok(asked.includes(null), 'the sum of all machines, not one machine')
  })

  it('clears held samples immediately on profile switch so old graphs never flash', async () => {
    const now = Date.now()
    let resolveB!: (samples: { at: number; cpu?: number; memory: number }[]) => void
    api.usageHistory = id => {
      if (id === 'a') return Promise.resolve([{ at: now - 4000, cpu: 50, memory: 2 * GIB }])
      return new Promise(res => { resolveB = res })
    }
    const seen: { id: string; count: number }[] = []
    function Probe({ id }: { id: string }) {
      const { samples } = useKeptHistory(id, undefined)
      seen.push({ id, count: samples.length })
      return h('span', { 'data-count': String(samples.length) }, String(samples.length))
    }
    const view = renderUi(h(Probe, { id: 'a' }))
    await waitFor(() => assert.equal(view.container.querySelector('[data-count="1"]')?.textContent, '1'))
    seen.length = 0
    view.rerender(h(Probe, { id: 'b' }))
    assert.equal(seen[0]?.id, 'b')
    assert.equal(seen[0]?.count, 0, 'profile switch never flashes profile A samples')
    resolveB([{ at: now - 2000, cpu: 10, memory: GIB }])
    await waitFor(() => assert.equal(view.container.querySelector('[data-count="1"]')?.textContent, '1'))
    view.unmount()
  })
})

describe('preview usage', () => {
  it('has 15 minutes of history for every running sample profile, and their sum, the same each time', async () => {
    const { previewUsage, previewUsageHistory } = await import('../src/shared/api-preview-usage.ts')
    const now = 1_700_000_000_000
    const kept = previewUsageHistory('a', ['a', 'b'], now)
    assert.equal(kept.length, 450, 'a reading each 2 s over 15 minutes')
    assert.deepEqual(previewUsageHistory('a', ['a', 'b'], now), kept, 'deterministic')
    assert.deepEqual(previewUsageHistory('c', ['a', 'b'], now), [], 'none for a machine not running')
    const sums = previewUsageHistory(null, ['a', 'b'], now)
    const b = previewUsageHistory('b', ['a', 'b'], now)
    assert.equal(sums.at(-1)?.memory, (kept.at(-1)?.memory ?? 0) + (b.at(-1)?.memory ?? 0))
    const live = previewUsage(['a', 'b'], now)
    assert.ok(Math.abs(live.machines.a.memory - (kept.at(-1)?.memory ?? 0)) < 5_000_000, 'the live reading carries on from the history')
    assert.equal(live.cores, 10)
  })
})
