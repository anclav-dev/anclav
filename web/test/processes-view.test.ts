/* «Processes» and the menu bar window on the sample machine
   (`api-preview-processes.ts`): the first sample replaces the skeletons, a
   search narrows the list, a process asked to end goes, the machine's init
   offers no way to end it; the menu bar window lists the running machine
   with its numbers and the app's actions. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ProcessesSection } from '../src/features/profile/ProcessesSection.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import type { ProfileDetail } from '../src/shared/api-types.ts'

// Without an observer `NearView` mounts every row (the test page never scrolls).
const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

const profile = { id: 'client-a', name: 'Client A', state: 'running' } as ProfileDetail
const rowOf = (pid: number) => document.querySelector(`[data-pid="${pid}"]`)

describe('processes section', () => {
  it('shows the machine and its processes, searches them, and ends one on the person’s ask', async () => {
    renderUi(h(ProcessesSection, { profile }))
    assert.ok(screen.getByLabelText('Loading processes'), 'a skeleton until the first sample')
    await waitFor(() => assert.ok(rowOf(1502)), { timeout: 4000 })
    assert.ok(screen.getByText('of 4 cores'))
    // The charts draw from the first sample, their scale said under them.
    const chart = screen.getByRole('img', { name: 'Processor over the last minute' })
    assert.equal(chart.querySelectorAll('path').length, 2)
    assert.match(chart.textContent ?? '', /^up to \d+ %$/)
    assert.ok(within(rowOf(1) as HTMLElement).getByLabelText('Keeps the machine running'))
    assert.ok(within(rowOf(1) as HTMLElement).queryByRole('button', { name: 'End process' }) === null)

    fireEvent.change(screen.getByLabelText('Search processes'), { target: { value: 'sleep 300' } })
    await waitFor(() => assert.equal(document.querySelectorAll('[data-pid]').length, 1))
    assert.ok(screen.getByText('1 of 12'))

    await userClick(within(rowOf(1502) as HTMLElement).getByRole('button', { name: 'End process' }))
    await userClick(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'End process' }))
    await waitFor(() => assert.ok(rowOf(1502) === null, 'still listed'), { timeout: 4000 })
  })

  it('says a stopped machine has nothing running, with a way to start it', () => {
    renderUi(h(ProcessesSection, { profile: { ...profile, state: 'stopped' } }))
    assert.ok(screen.getByText('The machine is stopped: nothing runs in it.'))
    assert.ok(screen.getByRole('button', { name: 'Start' }))
  })
})

describe('menu bar window', () => {
  it('lists the running machines with their numbers, the others to start, and the app’s actions', async () => {
    renderUi(h(TrayWindow))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Open Client A' })), { timeout: 4000 })
    await waitFor(() => assert.ok(screen.getAllByText('444 MB').length >= 1), { timeout: 4000 })
    assert.equal(screen.getAllByRole('button', { name: 'Stop' }).length, 2, 'the two running profiles')
    assert.equal(screen.getAllByRole('button', { name: 'Start' }).length, 2, 'the two stopped profiles')
    assert.ok(screen.getByRole('button', { name: 'Open anclav' }))
    assert.ok(screen.getByRole('button', { name: 'Settings' }))
    assert.ok(screen.getByRole('button', { name: 'Quit' }))
    assert.ok(screen.getByRole('button', { name: 'Quit & stop machines' }))
  })
})
