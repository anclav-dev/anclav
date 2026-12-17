/* A running machine takes another exit only when it starts again: changing it
   asks «Restart the machine?» first. «Restart» saves the exit and restarts the
   machine; «Cancel» changes nothing. A stopped machine is not asked. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { useRestartAsk } from '../src/features/profile/useRestartAsk.tsx'
import { api, type ProfileDetail } from '../src/shared/api.ts'

const was = { setExit: api.setExit, listProxies: api.listProxies }
afterEach(() => { Object.assign(api, was) })

function profileWith(state: 'running' | 'stopped'): ProfileDetail {
  const exitView = { kind: 'system', hasPassword: false }
  return {
    id: 'rr', name: 'Rr', state, location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 }, stale: false, outdated: false, exitChanged: false,
    components: [], browserCap: 'ready', projects: 0, encrypted: false,
  } as unknown as ProfileDetail
}

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

function stub() {
  const set: unknown[] = []
  api.listProxies = async () => []
  api.setExit = async (_id, input) => { set.push(input); return profileWith('running') }
  return set
}

describe('changing a running machine’s exit', () => {
  it('asks first; «Cancel» changes nothing', async () => {
    const set = stub()
    let restarted = 0
    renderUi(h(ExitSection, { profile: profileWith('running'), onChange: () => {}, onRestart: () => { restarted++ } }))
    await pickOption('Exit', 'Offline')
    await screen.findByRole('alertdialog')
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByRole('alertdialog'), null))
    assert.deepEqual(set, [])
    assert.equal(restarted, 0)
    assert.equal(screen.queryByText('Restart the machine to apply'), null, 'no note to restart by hand')
  })

  it('saves the exit and restarts the machine on «Restart»', async () => {
    const set = stub()
    let restarted = 0
    renderUi(h(ExitSection, { profile: profileWith('running'), onChange: () => {}, onRestart: () => { restarted++ } }))
    await pickOption('Exit', 'Offline')
    await userClick(await screen.findByRole('button', { name: 'Restart' }))
    await waitFor(() => assert.deepEqual(set, [{ kind: 'none' }]))
    await waitFor(() => assert.equal(restarted, 1))
  })

  it('does not ask for a stopped machine', async () => {
    const set = stub()
    renderUi(h(ExitSection, { profile: profileWith('stopped'), onChange: () => {}, onRestart: () => {} }))
    await pickOption('Exit', 'Offline')
    await waitFor(() => assert.deepEqual(set, [{ kind: 'none' }]))
    assert.equal(screen.queryByRole('alertdialog'), null)
  })

  it('confirming «Restart» never invokes onCancel and keeps the chosen kind while saving', async () => {
    let cancelled = 0
    const confirmed: string[] = []
    function Harness() {
      const ask = useRestartAsk<string>({
        onRestart: v => confirmed.push(v),
        onCancel: () => { cancelled += 1 },
      })
      return h('div', null,
        h('button', { type: 'button', onClick: () => ask.ask('proxy') }, 'Trigger'),
        ask.dialog('Takes effect after restart.'),
      )
    }
    const view = renderUi(h(Harness))
    await userClick(screen.getByRole('button', { name: 'Trigger' }))
    await screen.findByRole('alertdialog')
    await userClick(screen.getByRole('button', { name: 'Restart' }))
    await waitFor(() => assert.deepEqual(confirmed, ['proxy']))
    assert.equal(cancelled, 0, 'confirming Restart must never fire onCancel')
    view.unmount()

    let release!: (p: ProfileDetail) => void
    api.listProxies = async () => []
    api.setExit = () => new Promise(resolve => { release = resolve })
    renderUi(h(ExitSection, { profile: profileWith('running'), onChange: () => {}, onRestart: () => {} }))
    await pickOption('Exit', 'Offline')
    await userClick(await screen.findByRole('button', { name: 'Restart' }))
    await waitFor(() => assert.equal(screen.queryByRole('alertdialog'), null))
    assert.equal(
      screen.getByRole('combobox', { name: 'Exit' }).textContent?.includes('Offline'),
      true,
      'chosen exit must stay selected while the save is in flight',
    )
    await act(async () => { release(profileWith('running')) })
  })
})
