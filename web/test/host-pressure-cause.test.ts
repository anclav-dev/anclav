/* The host pressure notice tells anclav's machines from the rest of the
   computer: it offers to stop machines only when they carry a real part of
   the load, and says plainly when other programs are the cause. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { SidebarHostPressure } from '../src/app/SidebarHostPressure.tsx'
import type { HostPressure } from '../src/shared/api.ts'
import { resetHostPressureForTest } from '../src/shared/host-pressure.ts'
import {
  machineUseWords, machinesToOffer, percentWord, pressureSentences, pressureTitle,
} from '../src/shared/host-pressure-words.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'

const MACHINE = { id: 'anclav', name: 'anclav', memoryBytes: Math.round(2.8 * 1024 ** 3), cpuPercent: 1 }

/** The reported case: the processor is saturated, the only machine uses 1 %. */
const CPU_BY_OTHERS: HostPressure = {
  memory: 'none',
  cpu: 'severe',
  disk: 'none',
  cpuShare: { cause: 'other_programs', machinesPercent: 1 },
  heaviestProfiles: [MACHINE],
  severeSince: { cpu: 1_700_000_000_000 },
}

const CPU_BY_MACHINES: HostPressure = {
  ...CPU_BY_OTHERS,
  cpuShare: { cause: 'machines', machinesPercent: 71.6 },
  heaviestProfiles: [
    { id: 'build', name: 'Build', memoryBytes: Math.round(3.6 * 1024 ** 3), cpuPercent: 64.2 },
    { ...MACHINE, cpuPercent: 7.4 },
  ],
}

const BOTH: HostPressure = {
  ...CPU_BY_MACHINES,
  memory: 'severe',
  memoryShare: { cause: 'other_programs', machinesPercent: 9 },
  severeSince: { cpu: 1_700_000_000_000, memory: 1_700_000_000_000 },
}

afterEach(() => {
  setLangForTests('en')
  resetHostPressureForTest(undefined, null)
  document.body.innerHTML = ''
})

describe('host pressure words', () => {
  it('say other programs load the computer and never advise stopping a machine', () => {
    assert.equal(pressureTitle(['cpu'], CPU_BY_OTHERS), 'Processor busy with other programs')
    assert.deepEqual(pressureSentences(['cpu'], CPU_BY_OTHERS), [
      'This computer is loaded by other programs: anclav machines use 1% of the processor. Close programs you don’t need.',
    ])
    assert.deepEqual(machinesToOffer(['cpu'], CPU_BY_OTHERS), [])

    setLangForTests('ru', ru)
    assert.equal(pressureTitle(['cpu'], CPU_BY_OTHERS), 'Процессор занят другими программами')
    const [sentence] = pressureSentences(['cpu'], CPU_BY_OTHERS)
    assert.equal(sentence, 'Компьютер загружен другими программами: машины anclav занимают 1% процессора. Закройте ненужные программы.')
    assert.doesNotMatch(sentence, /Остановите/)
  })

  it('name the machines as the cause with their share, and offer them', () => {
    assert.equal(pressureTitle(['cpu'], CPU_BY_MACHINES), 'anclav machines are loading the processor')
    assert.match(pressureSentences(['cpu'], CPU_BY_MACHINES)[0], /^anclav machines are using 72% of this computer’s processor\. Stop one/)
    assert.equal(machinesToOffer(['cpu'], CPU_BY_MACHINES).length, 2)

    const mixed: HostPressure = { ...CPU_BY_MACHINES, cpuShare: { cause: 'mixed', machinesPercent: 30 } }
    assert.equal(pressureTitle(['cpu'], mixed), 'High CPU load')
    assert.match(pressureSentences(['cpu'], mixed)[0], /both by anclav machines \(30% of it\) and by other programs/)
    assert.equal(machinesToOffer(['cpu'], mixed).length, 2)
  })

  it('word each pressed resource on its own when both are pressed', () => {
    assert.equal(pressureTitle(['memory', 'cpu'], BOTH), 'High system load')
    assert.deepEqual(pressureSentences(['memory', 'cpu'], BOTH).map(s => s.split(':')[0].split('.')[0]), [
      'Memory is taken by other programs',
      'anclav machines are using 72% of this computer’s processor',
    ])
    assert.equal(machinesToOffer(['memory', 'cpu'], BOTH).length, 2, 'the processor part is the machines’')
    assert.deepEqual(machinesToOffer(['memory'], BOTH), [], 'memory alone is other programs’')
  })

  it('keep a neutral line and offer nothing while the cause is unknown', () => {
    const unknown: HostPressure = { ...CPU_BY_OTHERS, cpuShare: undefined }
    assert.equal(pressureTitle(['cpu'], unknown), 'High CPU load')
    assert.deepEqual(pressureSentences(['cpu'], unknown), ['This computer’s processor is under sustained heavy load.'])
    assert.deepEqual(machinesToOffer(['cpu'], unknown), [])
  })

  it('label every number of a machine', () => {
    assert.equal(machineUseWords(MACHINE), '2.8 GB of memory · processor 1%')
    assert.equal(machineUseWords({ ...MACHINE, cpuPercent: 0.2 }), '2.8 GB of memory · processor less than 1%')
    assert.equal(machineUseWords({ ...MACHINE, cpuPercent: undefined }), '2.8 GB of memory')
    assert.equal(percentWord(33.6), '34%')
    setLangForTests('ru', ru)
    assert.equal(machineUseWords({ ...MACHINE, cpuPercent: 34 }), '2,8 ГБ памяти · процессор 34%')
  })
})

describe('SidebarHostPressure: whose load it is', () => {
  it('shows no Stop and no stop advice when other programs load the computer', async () => {
    resetHostPressureForTest({ pressure: CPU_BY_OTHERS, dismissals: [] }, null)
    renderUi(h(SidebarHostPressure))

    await userClick(screen.getByRole('button', { name: 'Processor busy with other programs' }))
    await waitFor(() => assert.ok(screen.getByText(/This computer is loaded by other programs/)))
    assert.equal(screen.queryAllByRole('button', { name: 'Stop' }).length, 0)
    assert.equal(screen.queryByText('anclav'), null, 'no machine list')
    const popup = document.querySelector('[data-slot="popover-popup"]') ?? document.body
    assert.doesNotMatch(popup.textContent ?? '', /\bStop\b/)
  })

  it('lists the machines with labeled numbers and Stop when they are the cause', async () => {
    resetHostPressureForTest({ pressure: CPU_BY_MACHINES, dismissals: [] }, null)
    renderUi(h(SidebarHostPressure))

    await userClick(screen.getByRole('button', { name: 'anclav machines are loading the processor' }))
    await waitFor(() => assert.ok(screen.getByText('Build')))
    assert.equal(screen.getAllByRole('button', { name: 'Stop' }).length, 2)
    const stats = screen.getByText('3.6 GB of memory · processor 64%')
    assert.ok(!stats.className.includes('font-mono'), 'numbers use the ordinary font')
  })

  it('says both parts and still offers the machines in a mixed case', async () => {
    resetHostPressureForTest({ pressure: BOTH, dismissals: [] }, null)
    renderUi(h(SidebarHostPressure))

    await userClick(screen.getByRole('button', { name: 'High system load' }))
    await waitFor(() => assert.ok(screen.getByText(/Memory is taken by other programs/)))
    assert.ok(screen.getByText(/anclav machines are using 72% of this computer’s processor/))
    assert.equal(screen.getAllByRole('button', { name: 'Stop' }).length, 2)
  })
})
