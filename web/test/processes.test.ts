/* A machine's «Processes» and the menu bar window as plain data: what a
   search keeps, the order by a column (and kept under the pointer), the
   numbers as words, the charts' points; which profiles show as running
   machines and their load on their own scales. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { busiest, cpuWord, keepOrder, searched, upWord } from '../src/features/profile/process-table.ts'
import { defaultLayout, nextSort, sortedRows, type Sort } from '../src/features/profile/process-layout.ts'
import { pushPoint } from '../src/features/profile/useProcesses.ts'
import { CHART_SPAN_MS } from '../src/shared/time-chart-model.ts'
import { trayModel } from '../src/features/tray/tray-model.ts'
import type { ProcessRow, ProfileSummary, Usage } from '../src/shared/api-types.ts'

const NONE = {
  cpuTime: null, threads: null, wakeups: null, openFiles: null, diskRead: null, diskWritten: null,
  netSent: null, netReceived: null, packetsOut: null, packetsIn: null,
}
const row = (pid: number, name: string, cpu: number, memory: number, extra: Partial<ProcessRow> = {}): ProcessRow => ({
  pid, started: pid, name, args: '', user: 'dev', cpu, memory, up: 10, kind: 'user', ...NONE, ...extra,
})

const ROWS = [
  row(1, 'systemd', 2, 12, { user: 'root', kind: 'protected' }),
  row(812, 'sleep', 0, 1, { args: '300' }),
  row(900, 'node', 641, 236, { args: 'vite --port 5173' }),
  row(901, 'python3', 644, 128),
  row(77, 'cron', 0, 3, { user: 'root', kind: 'system' }),
]

const pids = (rows: ProcessRow[]) => rows.map(r => r.pid)
const BY_CPU: Sort = defaultLayout('cpu').sort
const shown = (query: string, sort: Sort) => sortedRows(searched(ROWS, query), sort)

describe('processes list', () => {
  it('sorts by CPU, busiest first, by whole percent so near ties keep the pid order', () => {
    assert.deepEqual(pids(shown('', BY_CPU)), [900, 901, 1, 77, 812])
  })

  it('turns the order around on the same column and starts a new one in its natural order', () => {
    const byName = nextSort(BY_CPU, 'name')
    assert.deepEqual(byName, { key: 'name', direction: 'asc' })
    assert.deepEqual(pids(shown('', byName)), [77, 900, 901, 812, 1])
    assert.deepEqual(nextSort(byName, 'name'), { key: 'name', direction: 'desc' })
    assert.deepEqual(nextSort(byName, 'memory'), { key: 'memory', direction: 'desc' })
    assert.deepEqual(pids(shown('', { key: 'memory', direction: 'asc' })), [812, 77, 1, 901, 900])
  })

  it('puts the processes with no number read last, whichever way the list runs', () => {
    const rows = [row(1, 'a', 0, 0, { diskWritten: 5 }), row(2, 'b', 0, 0), row(3, 'c', 0, 0, { diskWritten: 9 })]
    assert.deepEqual(pids(sortedRows(rows, { key: 'diskWritten', direction: 'desc' })), [3, 1, 2])
    assert.deepEqual(pids(sortedRows(rows, { key: 'diskWritten', direction: 'asc' })), [1, 3, 2])
  })

  it('keeps the rows matching every word in the name, arguments, user or pid', () => {
    assert.deepEqual(pids(shown('sleep 300', BY_CPU)), [812])
    assert.deepEqual(pids(shown('ROOT', BY_CPU)), [1, 77])
    assert.deepEqual(pids(shown('5173', BY_CPU)), [900])
    assert.deepEqual(pids(shown('812', BY_CPU)), [812])
    assert.deepEqual(shown('nothing like it', BY_CPU), [])
  })

  it('keeps the order the pointer found, with new processes at the end', () => {
    const held = [901, 900, 812]
    const now = [row(900, 'node', 0, 1), row(5, 'new', 999, 1), row(812, 'sleep', 0, 1), row(901, 'python3', 0, 1)]
    assert.deepEqual(pids(keepOrder(now, held)), [901, 900, 812, 5])
    assert.deepEqual(pids(keepOrder(now, null)), [900, 5, 812, 901])
  })

  it('says the numbers in their units', () => {
    assert.equal(cpuWord(0), '0.0 %')
    assert.equal(cpuWord(1824), '182.4 %')
    assert.equal(upWord(45), '45 s')
    assert.equal(upWord(12 * 60), '12 min')
    assert.equal(upWord(3 * 3600 + 5 * 60), '3 h 05')
    assert.equal(upWord(2 * 86400 + 4 * 3600), '2 d 4 h')
    assert.equal(busiest(ROWS, r => r.cpu)?.name, 'python3')
    assert.equal(busiest([row(3, 'idle', 0, 0)], r => r.cpu), null)
  })

  it('keeps the samples a chart shows, no further back', () => {
    let points = pushPoint([], { at: 0, value: 0.5 })
    for (let at = 1000; at <= CHART_SPAN_MS + 5000; at += 1000) points = pushPoint(points, { at, value: 0.1 })
    assert.equal(points.at(-1)?.at, CHART_SPAN_MS + 5000)
    assert.ok(points.every(p => p.at > 5000), 'older than the span: dropped')
  })
})

const profile = (id: string, state: ProfileSummary['state'], cores = 2, memoryMib = 2048): ProfileSummary => ({
  id, name: id, state, exit: 'none', hardware: { cpu: 'x', cores, memoryMib }, projects: 0, browserCap: 'notInstalled',
})

describe('menu bar window', () => {
  const profiles = [profile('b', 'running'), profile('a', 'starting'), profile('c', 'stopped'), profile('d', 'failed')]
  const usage: Usage = {
    machines: { b: { memory: 1024 * 1024 * 1024, cpu: 25, up: 5 }, a: { memory: 10 } },
    app: { memory: 1, cpu: 0 },
    total: { memory: 1024 * 1024 * 1024 + 11, cpu: 25 },
    // A quarter of a 4-core computer is one core: half of a 2-core machine.
    cores: 4,
  }

  it('shows the machines that are up by name, the rest after them, and the total', () => {
    const m = trayModel(profiles, usage)
    assert.deepEqual(m.up.map(r => r.id), ['a', 'b'])
    assert.deepEqual(m.down.map(r => r.id), ['c', 'd'])
    assert.equal(m.total?.memory, usage.total.memory)
    assert.equal(m.up[1].use?.cpu, 25)
    assert.equal(m.up[1].cpuShare, 0.5, 'the machine\'s own cores are its scale, as in the top bar')
    assert.deepEqual(trayModel([], null), { up: [], down: [], total: null })
  })
})
