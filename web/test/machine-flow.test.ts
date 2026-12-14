/* Start and stop in the profile's header (`features/profile/machine-flow`): a
   click answers at once, the core's state takes over when it comes, and a
   failure gives the button back. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

const { machineView, machineWord, press, settle, waiting } = await import('../src/features/profile/machine-flow.ts')

describe('start and stop', () => {
  it('offers Start on a stopped or failed machine and Stop on a running one', () => {
    assert.deepEqual(machineView('stopped', null), { action: 'start', busy: false, restarting: false, shown: 'stopped', canConnect: false, canBrowse: true })
    assert.equal(machineView('failed', null).action, 'start')
    assert.deepEqual(machineView('running', null), { action: 'stop', busy: false, restarting: false, shown: 'running', canConnect: true, canBrowse: true })
  })

  it('turns busy at the click, before the core answers', () => {
    const pending = press('stopped', null)
    assert.deepEqual(pending, { action: 'start', from: 'stopped' })
    const v = machineView('stopped', pending)
    assert.equal(v.shown, 'starting')
    assert.equal(v.busy, true)
    assert.equal(v.canConnect, false)
    assert.equal(v.canBrowse, v.shown !== 'stopping')
  })

  it('follows the core once it moves: starting, then running', () => {
    const pending = press('stopped', null)
    assert.equal(waiting('starting', pending), false)
    assert.deepEqual(machineView('starting', pending), { action: 'start', busy: true, restarting: false, shown: 'starting', canConnect: false, canBrowse: true })
    assert.deepEqual(machineView('running', pending), { action: 'stop', busy: false, restarting: false, shown: 'running', canConnect: true, canBrowse: true })
  })

  it('stops the same way', () => {
    const pending = press('running', null)
    assert.deepEqual(pending, { action: 'stop', from: 'running' })
    assert.equal(machineView('running', pending).shown, 'stopping')
    assert.equal(machineView('stopped', pending).action, 'start')
  })

  it('reads «Restarting» and takes no click while a restart runs', () => {
    const v = machineView('stopped', null, true)
    assert.equal(v.busy, true)
    assert.equal(v.restarting, true)
    assert.equal(machineWord(v), 'Restarting')
    assert.equal(machineWord(machineView('running', null)), 'Running')
  })

  it('ignores a second click while busy', () => {
    const pending = press('stopped', null)
    assert.equal(press('stopped', pending), pending)
    assert.equal(press('starting', pending), pending)
  })

  it('gives the button back when the start failed', () => {
    const pending = press('stopped', null)
    // The core reports the failure; the page drops the click.
    assert.deepEqual(machineView('failed', pending), { action: 'start', busy: false, restarting: false, shown: 'failed', canConnect: false, canBrowse: true })
    assert.deepEqual(machineView('stopped', null).busy, false)
  })

  it('spends the click once the machine moved, so a failed start is not busy again', () => {
    let pending = press('stopped', null)
    pending = settle('stopped', pending)
    assert.notEqual(pending, null, 'still where it was clicked')
    pending = settle('starting', pending)
    assert.equal(pending, null)
    assert.equal(machineView('stopped', pending).busy, false)
  })

  it('shows a machine started elsewhere (the command line) as it is', () => {
    assert.equal(machineView('starting', null).busy, true)
    assert.equal(machineView('stopping', null).action, 'stop')
  })
})
