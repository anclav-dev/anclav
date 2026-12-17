/* Choosing Tor as a profile's exit asks first: Tor is not recommended for AI
   agents. «Cancel» is the main button and keeps the exit as it was; «Choose
   Tor» sets it. A profile already on Tor is not asked again. Same in the new
   profile dialog. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { ExitSelect } from '../src/features/profiles/NewProfileNetworkField.tsx'
import type { ExitChoice } from '../src/features/profiles/new-profile-model.ts'
import { api, type ProfileDetail } from '../src/shared/api.ts'

const was = { setExit: api.setExit, listProxies: api.listProxies }
afterEach(() => { Object.assign(api, was) })

function profileWith(exitView: ProfileDetail['exitView']): ProfileDetail {
  return {
    id: 'tr', name: 'Tr', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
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
  api.setExit = async (_id, input) => { set.push(input); return profileWith({ kind: 'tor', hasPassword: false }) }
  return set
}

const TITLE = 'Tor is not recommended for AI agents'

describe('choosing Tor as a profile’s exit', () => {
  it('asks first; «Cancel» keeps the exit as it was', async () => {
    const set = stub()
    renderUi(h(ExitSection, { profile: profileWith({ kind: 'none', hasPassword: false }), onChange: () => {} }))
    await pickOption('Exit', 'Tor')
    const dialog = await screen.findByRole('alertdialog')
    assert.ok(dialog.textContent?.includes(TITLE))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByRole('alertdialog'), null))
    assert.deepEqual(set, [], 'nothing changed')
    assert.ok(screen.getByRole('combobox', { name: 'Exit' }).textContent?.includes('Offline'))
  })

  it('sets Tor on «Choose Tor»', async () => {
    const set = stub()
    renderUi(h(ExitSection, { profile: profileWith({ kind: 'none', hasPassword: false }), onChange: () => {} }))
    await pickOption('Exit', 'Tor')
    await userClick(await screen.findByRole('button', { name: 'Choose Tor' }))
    await waitFor(() => assert.deepEqual(set, [{ kind: 'tor', bridges: [] }]))
  })

  it('is not asked for a profile already on Tor', async () => {
    stub()
    renderUi(h(ExitSection, { profile: profileWith({ kind: 'tor', hasPassword: false }), onChange: () => {} }))
    await waitFor(() => assert.ok(screen.getByRole('combobox', { name: 'Exit' }).textContent?.includes('Tor')))
    assert.equal(screen.queryByRole('alertdialog'), null)
  })

  it('asks in the new profile dialog too', async () => {
    const picked: ExitChoice[] = []
    renderUi(h(ExitSelect, { value: 'none', proxies: [], onChange: next => picked.push(next), onClearError: () => {} }))
    await pickOption('Network', 'Tor network')
    await screen.findByRole('alertdialog')
    assert.deepEqual(picked, [], 'not before the answer')
    await userClick(screen.getByRole('button', { name: 'Choose Tor' }))
    await waitFor(() => assert.deepEqual(picked, ['tor']))
  })
})
