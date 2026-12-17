/* The process monitor's views as plain data: each view's columns, what an
   older machine can give, the person's layout (shown, order, widths, sort)
   checked when read back, where a dragged heading lands, the view menu,
   and the further numbers as words. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import {
  COLUMNS, TAB_COLUMNS, columnAvailable, cpuTimeWord, tabAvailable,
} from '../src/features/profile/process-columns.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { dropAt, movesSomething } from '../src/features/profile/process-drag.ts'
import {
  MAX_WIDTH, MIN_WIDTH, checkedLayout, defaultLayout, detailsOf, moveColumn, readChartsShown, readLayouts, readTab,
  resizeColumn, shownColumns, toggleColumn, widthOf, writeChartsShown, writeLayout, writeLayouts, writeTab,
} from '../src/features/profile/process-layout.ts'
import { moveEntries, viewMenuEntries } from '../src/features/profile/process-menu.ts'
import type { ProcessReads } from '../src/shared/api-types.ts'

/** A storage of its own for each test. */
function memory() {
  const kept = new Map<string, string>()
  return {
    getItem: (k: string) => kept.get(k) ?? null,
    setItem: (k: string, v: string) => { kept.set(k, v) },
    removeItem: (k: string) => { kept.delete(k) },
  }
}

const NEW: ProcessReads = { times: true, details: ['cpu'], networkUnsupported: false }
const OLD: ProcessReads = { times: false, details: [], networkUnsupported: false }

describe('process views', () => {
  afterEach(() => setLangForTests('en'))

  it('give each view its own columns, the name first', () => {
    assert.deepEqual(TAB_COLUMNS.cpu.shown, ['name', 'cpu', 'cpuTime', 'threads', 'wakeups', 'pid', 'user'])
    assert.deepEqual(TAB_COLUMNS.memory.shown, ['name', 'memory', 'threads', 'openFiles', 'pid', 'user'])
    assert.deepEqual(TAB_COLUMNS.disk.shown, ['name', 'diskWritten', 'diskRead', 'pid', 'user'])
    assert.deepEqual(TAB_COLUMNS.network.shown, ['name', 'netSent', 'netReceived', 'packetsOut', 'packetsIn', 'pid', 'user'])
  })

  it('offer an older machine only what it can give, and every column before the first sample', () => {
    assert.ok(columnAvailable('wakeups', NEW))
    assert.ok(!columnAvailable('wakeups', OLD) && columnAvailable('cpu', OLD) && columnAvailable('pid', OLD))
    assert.ok(columnAvailable('wakeups', null))
    assert.ok(!tabAvailable('disk', OLD) && !tabAvailable('network', OLD) && tabAvailable('cpu', OLD))
    const layout = defaultLayout('cpu')
    assert.deepEqual(shownColumns(layout, k => columnAvailable(k, OLD)), ['name', 'cpu', 'pid', 'user'])
  })

  it('say processor time and a missing number plainly', () => {
    assert.equal(cpuTimeWord(4200), '4.2 s')
    assert.equal(cpuTimeWord(12 * 60_000 + 5000), '12:05')
    assert.equal(cpuTimeWord(3_755_000), '1:02:35')
    const row = { cpuTime: null, diskWritten: 2048, threads: 12000 } as never
    assert.equal(COLUMNS.cpuTime.text(row), '—')
    assert.equal(COLUMNS.diskWritten.text(row), '2 kB')
    assert.equal(COLUMNS.threads.text(row), '12,000')
    setLangForTests('ru', ru)
    assert.equal(cpuTimeWord(4200), '4,2 с')
    assert.equal(COLUMNS.threads.text(row), '12\u00a0000')
  })
})

describe('the person\'s layout', () => {
  it('shows, hides, moves and resizes columns; the name always shows and stays first', () => {
    let l = defaultLayout('cpu')
    l = toggleColumn(l, 'wakeups')
    assert.ok(l.hidden.includes('wakeups'))
    assert.equal(toggleColumn(l, 'name'), l)
    l = moveColumn(l, 'threads', 'cpu')
    assert.deepEqual(l.order.slice(0, 4), ['name', 'threads', 'cpu', 'cpuTime'])
    assert.equal(moveColumn(l, 'name', null), l)
    l = moveColumn(l, 'user', 'name')
    assert.equal(l.order[0], 'name', 'nothing lands before the name')
    l = moveColumn(l, 'pid', null)
    assert.equal(l.order.at(-1), 'pid')
    l = resizeColumn(l, 'cpu', 9999)
    assert.equal(widthOf(l, 'cpu'), MAX_WIDTH)
    assert.equal(widthOf(resizeColumn(l, 'cpu', 3), 'cpu'), MIN_WIDTH)
    assert.equal(widthOf(resizeColumn(l, 'cpu', null), 'cpu'), COLUMNS.cpu.width)
    assert.equal(widthOf(l, 'name'), null, 'the name takes the room left until resized')
  })

  it('reads back what it kept, per view, and makes a broken or older record whole', () => {
    const store = memory()
    const all = readLayouts(store)
    all.disk = toggleColumn(all.disk, 'diskRead')
    writeLayouts(all, store)
    assert.ok(readLayouts(store).disk.hidden.includes('diskRead'))
    assert.deepEqual(readLayouts(store).cpu, defaultLayout('cpu'))
    const broken = checkedLayout('cpu', { order: ['bogus', 'pid', 'pid', 'name'], hidden: ['name', 7], widths: { cpu: 1e9, x: 3 }, sort: { key: 'nope' } })
    assert.equal(broken.order[0], 'name')
    assert.equal(broken.order[1], 'pid')
    assert.deepEqual([...broken.order].sort(), [...defaultLayout('cpu').order].sort(), 'every column once')
    assert.ok(!broken.hidden.includes('name'))
    assert.deepEqual(broken.widths, { cpu: MAX_WIDTH })
    assert.deepEqual(broken.sort, defaultLayout('cpu').sort)
    store.setItem('anclav.processes.columns', 'not json')
    assert.deepEqual(readLayouts(store).memory, defaultLayout('memory'))
  })

  it('writes one view into what is stored, so the page and the window do not overwrite each other', () => {
    const store = memory()
    const page = readLayouts(store)
    // The window changes the disk view meanwhile.
    writeLayout('disk', toggleColumn(readLayouts(store).disk, 'diskRead'), store)
    // The page, still holding its older copy, changes the CPU view.
    writeLayout('cpu', toggleColumn(page.cpu, 'wakeups'), store)
    const both = readLayouts(store)
    assert.ok(both.disk.hidden.includes('diskRead') && both.cpu.hidden.includes('wakeups'))
  })

  it('asks only the costlier numbers of the columns shown', () => {
    assert.deepEqual(detailsOf(defaultLayout('cpu')), ['cpu'])
    assert.deepEqual(detailsOf(toggleColumn(defaultLayout('cpu'), 'wakeups')), [], 'no thread is read for a hidden column')
    assert.deepEqual(detailsOf(defaultLayout('network')), ['network'])
    assert.deepEqual(detailsOf(toggleColumn(toggleColumn(defaultLayout('disk'), 'diskRead'), 'diskWritten')), [])
  })

  it('keeps the charts per profile and place, and the view last shown', () => {
    const store = memory()
    assert.ok(readChartsShown('panel', 'a', store))
    writeChartsShown('panel', 'a', false, store)
    assert.ok(!readChartsShown('panel', 'a', store))
    assert.ok(readChartsShown('window', 'a', store), 'the window is apart from the page')
    assert.ok(readChartsShown('panel', 'b', store))
    writeChartsShown('panel', 'a', true, store)
    assert.ok(readChartsShown('panel', 'a', store))
    assert.equal(readTab(store), 'cpu')
    writeTab('network', store)
    assert.equal(readTab(store), 'network')
  })
})

describe('a dragged heading', () => {
  const cells = [
    { key: 'name', left: 0, right: 200 },
    { key: 'cpu', left: 212, right: 288 },
    { key: 'threads', left: 300, right: 364 },
    { key: 'pid', left: 376, right: 440 },
  ] as const

  it('lands before the first heading whose middle is right of the pointer, never before the name', () => {
    assert.deepEqual(dropAt(cells, 'pid', 10), { before: 'cpu', line: 212 })
    assert.deepEqual(dropAt(cells, 'cpu', 340), { before: 'pid', line: 376 })
    assert.deepEqual(dropAt(cells, 'cpu', 500), { before: null, line: 440 })
  })

  it('changes nothing when dropped onto its own place', () => {
    const order = ['name', 'cpu', 'threads', 'pid'] as const
    assert.ok(!movesSomething(order, 'threads', 'threads'))
    assert.ok(!movesSomething(order, 'threads', 'pid'))
    assert.ok(!movesSomething(order, 'pid', null))
    assert.ok(movesSomething(order, 'pid', 'cpu'))
  })
})

describe('moving a column without a drag', () => {
  it('moves it one place left or right, never before the name', () => {
    const shown = ['name', 'cpu', 'threads', 'pid'] as const
    const moves: [string, string | null][] = []
    const [left, right] = moveEntries(shown, 'threads', (k, b) => moves.push([k, b])) as { disabled?: boolean; run: () => void }[]
    left.run()
    right.run()
    assert.deepEqual(moves, [['threads', 'cpu'], ['threads', null]])
    const [firstLeft] = moveEntries(shown, 'cpu', () => {}) as { disabled?: boolean }[]
    assert.ok(firstLeft.disabled, 'the name stays first')
    assert.deepEqual(moveEntries(shown, 'name', () => {}), [])
  })
})

describe('the view menu', () => {
  it('lists the columns this machine can give, the charts where there are any, and the way back', () => {
    const layout = toggleColumn(defaultLayout('cpu'), 'wakeups')
    const toggled: string[] = []
    let reset = false
    const entries = viewMenuEntries({
      layout, available: k => columnAvailable(k, NEW), onToggle: k => toggled.push(k), onReset: () => { reset = true },
      charts: { shown: true, onToggle: () => toggled.push('charts') },
    })
    const items = entries.filter(e => e !== 'sep' && !('items' in e)) as { label: string; checked?: boolean; disabled?: boolean; run: () => void }[]
    assert.equal(items[0].label, 'Name')
    assert.ok(items[0].disabled)
    const wake = items.find(i => i.label === 'Wakeups')
    assert.equal(wake?.checked, false)
    wake?.run()
    items.find(i => i.label === 'Processor and memory charts')?.run()
    items.at(-1)?.run()
    assert.deepEqual(toggled, ['wakeups', 'charts'])
    assert.ok(reset)
    const old = viewMenuEntries({ layout, available: k => columnAvailable(k, OLD), onToggle: () => {}, onReset: () => {} })
    assert.ok(!old.some(e => e !== 'sep' && 'label' in e && e.label === 'Wakeups'), 'not offered on an older machine')
  })
})
