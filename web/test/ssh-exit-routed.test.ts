/* An SSH exit to the address of one of the person's servers kept with a route:
   its host key is never read from this computer. The refusal names the server
   and offers its way out: take that server itself (its checked key). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { api, CoreError, type ProfileDetail, type ServerView } from '../src/shared/api.ts'

const was = {
  listServers: api.listServers, probeSshExitHostKey: api.probeSshExitHostKey,
  serverSshExitPrefill: api.serverSshExitPrefill, listProxies: api.listProxies,
}
afterEach(() => { Object.assign(api, was) })

function profile(): ProfileDetail {
  const exitView = { kind: 'none', hasPassword: false }
  return {
    id: 'se', name: 'Se', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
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

describe('a host-key check refused for one of your routed servers', () => {
  it('names the server and takes it on «Use»', async () => {
    const filled: string[] = []
    api.listProxies = async () => []
    api.listServers = async () => [{ id: 'srv-1', name: 'box' } as unknown as ServerView]
    api.probeSshExitHostKey = async () => {
      throw new CoreError({ kind: 'invalid', code: 'sshExitRouted', params: { server: 'srv-1', name: 'box' } })
    }
    api.serverSshExitPrefill = async id => {
      filled.push(id)
      throw new Error('stop here')
    }
    renderUi(h(ExitSection, { profile: profile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: 'box.example.net' } })
    fireEvent.change(screen.getByLabelText('Port'), { target: { value: '22' } })
    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    await waitFor(() => assert.ok(screen.getByText(/is one of your servers and is reached only through its route/)))
    await userClick(screen.getByRole('button', { name: 'Use “box”' }))
    await waitFor(() => assert.deepEqual(filled, ['srv-1']))
  })
})
