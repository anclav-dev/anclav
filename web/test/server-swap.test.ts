/* A server with swap on: «Turn swap off» asks once, does it there and checks
   the server again (the row goes); a login without administrator rights
   changes nothing and shows the command to run by hand under «More». */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { api, CoreError, errorMessage, type ServerView, type SwapOffView } from '../src/shared/api.ts'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'
import { SWAP_OFF_COMMAND, SWAP_WIPE_COMMAND } from '../src/features/settings/components/ServerSwapRow.tsx'

const orig = {
  listServers: api.listServers,
  checkServer: api.checkServer,
  turnOffServerSwap: api.turnOffServerSwap,
  discoverSshServers: api.discoverSshServers,
  serverRestarts: api.serverRestarts,
  onServerRestarts: api.onServerRestarts,
  onServerInstall: api.onServerInstall,
}
afterEach(() => { Object.assign(api, orig) })

function makeServer(swap: boolean, swapWipe = false): ServerView {
  return {
    id: 'srv-1', name: 'box', host: '203.0.113.5', port: 22, user: 'deploy', isRoot: false, profiles: [],
    supportsMicroVm: true, supportsDirectHost: false, ownKey: null, publicKey: 'ssh-ed25519 AAAA',
    route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null, problems: [],
      facts: {
        os: 'Linux', machine: 'x86_64', kernel: '6.12.48', supportsCpuIdentity: false, kvm: 'usable', freeGib: 80,
        systemdUser: true, gocryptfs: true, swap, swapWipe, part: null,
      },
    },
    usable: true, installable: true,
  }
}

async function openServer(turnOff: () => Promise<SwapOffView>) {
  const calls: string[] = []
  api.listServers = async () => [makeServer(true)]
  api.checkServer = async () => makeServer(true)
  api.discoverSshServers = async () => []
  api.serverRestarts = async () => []
  api.onServerRestarts = () => () => {}
  api.onServerInstall = () => () => {}
  api.turnOffServerSwap = async id => { calls.push(id); return turnOff() }
  renderUi(h(ServerSettings))
  await userClick(await screen.findByRole('button', { name: 'box' }))
  await screen.findByText('Swap is on')
  await userClick(screen.getByRole('button', { name: 'Turn swap off' }))
  const dialog = await screen.findByRole('alertdialog')
  assert.ok(within(dialog).getByText(/swap lines in \/etc\/fstab are commented out/))
  await userClick(within(dialog).getByRole('button', { name: 'Turn swap off' }))
  return calls
}

describe('swap on a server', () => {
  it('is turned off after one confirmation and the row goes', async () => {
    const calls = await openServer(async () => ({ server: makeServer(false), partitions: [] }))
    await waitFor(() => assert.deepEqual(calls, ['srv-1']))
    await waitFor(() => assert.equal(screen.queryByText('Swap is on'), null))
    assert.equal(screen.queryByText('Swap is off'), null, 'nothing left on a partition: nothing to say')
  })

  it('tells what a swap partition still holds and how to wipe it', async () => {
    await openServer(async () => ({ server: makeServer(false), partitions: ['/dev/vdb1', '$(rm -rf ~)'] }))
    await waitFor(() => assert.ok(screen.getByText('Swap is off')))
    assert.ok(screen.getByText('sudo dd if=/dev/zero of=/dev/vdb1 bs=1M status=progress'))
    assert.equal(screen.queryByText(/of=\$\(rm/), null, 'a name that is not a device path gets no command')
  })

  it('words a server short of memory plainly', () => {
    const err = new CoreError({ kind: 'invalid', code: 'serverSwapNoRoom', params: { name: 'box', inSwap: '900', free: '400' } })
    assert.equal(errorMessage(err), 'On “box”, 900 MB is in swap and only 400 MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.')
  })

  it('says beside the row why nothing changed, with a way to try again', async () => {
    await openServer(async () => {
      throw new CoreError({ kind: 'invalid', code: 'serverSwapNoRoom', params: { name: 'box', inSwap: '900', free: '400' } })
    })
    const alert = await screen.findByRole('alert')
    assert.ok(alert.textContent?.includes('900 MB is in swap'), alert.textContent ?? '')
    assert.ok(screen.getByRole('button', { name: 'Retry' }))
    assert.ok(screen.getByText('Swap is on'), 'nothing changed')
  })

  it('tells a turn-off cut short before its files were wiped, and finishes it', async () => {
    const calls: string[] = []
    api.listServers = async () => [makeServer(false, true)]
    api.checkServer = async () => makeServer(false, true)
    api.discoverSshServers = async () => []
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.turnOffServerSwap = async id => { calls.push(id); return { server: makeServer(false), partitions: [] } }
    renderUi(h(ServerSettings))
    await userClick(await screen.findByRole('button', { name: 'box' }))
    await screen.findByText('Swap files not wiped yet')
    await userClick(screen.getByRole('button', { name: 'Finish wiping' }))
    await waitFor(() => assert.deepEqual(calls, ['srv-1']))
    await waitFor(() => assert.equal(screen.queryByText('Swap files not wiped yet'), null))
  })

  it('shows the command to run by hand when the login has no administrator rights', async () => {
    await openServer(async () => {
      throw new CoreError({ kind: 'invalid', code: 'serverNeedsRoot', params: { name: 'box' } })
    })
    await waitFor(() => assert.ok(screen.getByText('“box” logs in without administrator rights, so the app cannot turn swap off. Run this on the server:')))
    assert.ok(screen.getByText(SWAP_OFF_COMMAND))
    assert.ok(screen.getByText('Swap is on'), 'nothing changed')
  })

  it('shows the manual wipe command (not swapoff) when unwiped needs root, and Retry skips confirm', async () => {
    let calls = 0
    api.listServers = async () => [makeServer(false, true)]
    api.checkServer = async () => makeServer(false, true)
    api.discoverSshServers = async () => []
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.turnOffServerSwap = async () => {
      calls += 1
      if (calls === 1) throw new Error('temporary ssh drop')
      throw new CoreError({ kind: 'invalid', code: 'serverNeedsRoot', params: { name: 'box' } })
    }
    renderUi(h(ServerSettings))
    await userClick(await screen.findByRole('button', { name: 'box' }))
    await screen.findByText('Swap files not wiped yet')
    await userClick(screen.getByRole('button', { name: 'Finish wiping' }))
    await screen.findByRole('alert')
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(screen.queryByRole('alertdialog'), null, 'Retry on unwiped must not open Turn swap off confirm')
    await waitFor(() => assert.equal(calls, 2))
    await waitFor(() => assert.ok(screen.getByText('“box” logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:')))
    assert.ok(screen.getByText(SWAP_WIPE_COMMAND))
    assert.equal(screen.queryByText(SWAP_OFF_COMMAND), null, 'must not show SWAP_OFF_COMMAND when unwiped')
  })
})
