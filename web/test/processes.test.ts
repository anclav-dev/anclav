/* A machine's «Processes» and the menu bar window as plain data: what a
   search keeps, the order by a column (and kept under the pointer), the
   numbers as words, the charts' history; which profiles show as running
   machines and their load on their own scales. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import {
  DEFAULT_SORT, busiest, cpuWord, keepOrder, nextSort, shownRows, upWord,
} from '../src/features/profile/process-table.ts'
import { HISTORY, pushPoint } from '../src/features/profile/useProcesses.ts'
import { binaryCeil, niceCeil, scaleTop } from '../src/shared/ui/live-area.tsx'
import { HISTORY as TRAY_HISTORY, addReading, trayModel } from '../src/features/tray/tray-model.ts'
import type { ProcessRow, ProfileSummary, Usage } from '../src/shared/api-types.ts'

const row = (pid: number, name: string, cpu: number, memory: number, extra: Partial<ProcessRow> = {}): ProcessRow => ({
  pid, started: pid, name, args: '', user: 'dev', cpu, memory, up: 10, kind: 'user', ...extra,
})

const ROWS = [
  row(1, 'systemd', 2, 12, { user: 'root', kind: 'protected' }),
  row(812, 'sleep', 0, 1, { args: '300' }),
  row(900, 'node', 641, 236, { args: 'vite --port 5173' }),
  row(901, 'python3', 644, 128),
  row(77, 'cron', 0, 3, { user: 'root', kind: 'system' }),
]

const pids = (rows: ProcessRow[]) => rows.map(r => r.pid)

describe('processes list', () => {
  it('sorts by CPU, busiest first, by whole percent so near ties keep the pid order', () => {
    assert.deepEqual(pids(shownRows(ROWS, '', DEFAULT_SORT)), [900, 901, 1, 77, 812])
  })

  it('turns the order around on the same column and starts a new one in its natural order', () => {
    const byName = nextSort(DEFAULT_SORT, 'name')
    assert.deepEqual(byName, { key: 'name', direction: 'asc' })
    assert.deepEqual(pids(shownRows(ROWS, '', byName)), [77, 900, 901, 812, 1])
    assert.deepEqual(nextSort(byName, 'name'), { key: 'name', direction: 'desc' })
    assert.deepEqual(nextSort(byName, 'memory'), { key: 'memory', direction: 'desc' })
    assert.deepEqual(pids(shownRows(ROWS, '', { key: 'memory', direction: 'asc' })), [812, 77, 1, 901, 900])
  })

  it('keeps the rows matching every word in the name, arguments, user or pid', () => {
    assert.deepEqual(pids(shownRows(ROWS, 'sleep 300', DEFAULT_SORT)), [812])
    assert.deepEqual(pids(shownRows(ROWS, 'ROOT', DEFAULT_SORT)), [1, 77])
    assert.deepEqual(pids(shownRows(ROWS, '5173', DEFAULT_SORT)), [900])
    assert.deepEqual(pids(shownRows(ROWS, '812', DEFAULT_SORT)), [812])
    assert.deepEqual(shownRows(ROWS, 'nothing like it', DEFAULT_SORT), [])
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

  it('keeps a minute of the machine for its charts', () => {
    let bars = pushPoint([], { seq: 1, value: 0.5 })
    for (let seq = 2; seq <= HISTORY + 5; seq++) bars = pushPoint(bars, { seq, value: 0.1 })
    assert.equal(bars.length, HISTORY)
    assert.equal(bars[bars.length - 1].seq, HISTORY + 5)
    assert.equal(bars[0].seq, 6)
  })

  it('scales a chart to the minute it shows, a round number above its highest, never below its floor', () => {
    assert.equal(niceCeil(0.12), 0.2)
    assert.equal(niceCeil(0.3), 0.5)
    assert.equal(niceCeil(0.05), 0.05)
    assert.equal(binaryCeil(300 * 2 ** 20), 512 * 2 ** 20)
    const low = [{ seq: 1, value: 0.004 }, { seq: 2, value: 0.01 }]
    assert.equal(scaleTop(low, 0.05), 0.05, 'an idle machine reads as idle')
    assert.equal(scaleTop([...low, { seq: 3, value: 0.31 }], 0.05), 0.5)
    assert.equal(scaleTop([{ seq: 1, value: 1.3 * 2 ** 30 }], 2 ** 28, 'binary'), 2 ** 31)
  })
})

const profile = (id: string, state: ProfileSummary['state'], cores = 2, memoryMib = 2048): ProfileSummary => ({
  id, name: id, state, exit: 'none', hardware: { cpu: 'x', cores, memoryMib }, projects: 0, browserCap: 'notInstalled',
})

describe('menu bar window', () => {
  const profiles = [profile('b', 'running'), profile('a', 'starting'), profile('c', 'stopped'), profile('d', 'failed')]
  const usage: Usage = {
    machines: { b: { memory: 1024 * 1024 * 1024, cpu: 100, up: 5 }, a: { memory: 10 } },
    app: { memory: 1, cpu: 0 },
    total: { memory: 1024 * 1024 * 1024 + 11, cpu: 100 },
  }

  it('shows the machines that are up by name, the rest after them, and the total', () => {
    const m = trayModel(profiles, usage)
    assert.deepEqual(m.up.map(r => r.id), ['a', 'b'])
    assert.deepEqual(m.down.map(r => r.id), ['c', 'd'])
    assert.equal(m.total?.memory, usage.total.memory)
    assert.equal(m.up[1].use?.cpu, 100)
    assert.deepEqual(trayModel([], null), { up: [], down: [], total: null })
  })

  it('draws each machine’s load on the scale of its own limits and forgets one that stopped', () => {
    const m = trayModel(profiles, usage)
    const loads = addReading({}, m, 1)
    assert.deepEqual(loads.b.cpu, [{ seq: 1, share: 0.5 }], 'one core of two')
    assert.deepEqual(loads.b.memory, [{ seq: 1, share: 0.5 }], '1 GiB of 2')
    assert.deepEqual(loads.a.cpu, [], 'no CPU share on a first reading')
    let more = loads
    for (let seq = 2; seq <= TRAY_HISTORY + 3; seq++) more = addReading(more, m, seq)
    assert.equal(more.b.cpu.length, TRAY_HISTORY)
    const stopped = trayModel([profile('b', 'stopped'), profile('a', 'running')], usage)
    assert.deepEqual(Object.keys(addReading(more, stopped, 99)), ['a'])
  })
})
