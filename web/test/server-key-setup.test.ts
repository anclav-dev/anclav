/* A server that does not accept the app's key yet (ADR 0019): the check right
   after «Add» uses the app's key only; when the key is not accepted, a small
   dialog shows the server's host key to confirm first, then logs in once with
   what the person picks (the password, or one key pair of theirs), the core
   adds the key, the dialog closes and the server reads as checked. A refused
   login is told in the app's words, never ssh's. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, errorMessage, type ServerHealth, type ServerView } from '../src/shared/api.ts'
import { AddServerDialog } from '../src/features/settings/components/AddServerDialog.tsx'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'

const orig = {
  ownKeys: api.ownKeys,
  ownKeyInfos: api.ownKeyInfos,
  confirmServerHostKey: api.confirmServerHostKey,
  addServer: api.addServer,
  checkServer: api.checkServer,
  addServerKey: api.addServerKey,
  listServers: api.listServers,
  serverRestarts: api.serverRestarts,
  onServerRestarts: api.onServerRestarts,
  onServerInstall: api.onServerInstall,
}

afterEach(() => { Object.assign(api, orig) })

const PASSWORD_FIELD = /^Password of root on 203\.0\.113\.5/
const FINGERPRINT = 'SHA256:q1Lr8XyZ0bN4cV7mK2pT9sW3dF6gH5jA8eU1iO0yRtE'

const CHECKED: ServerHealth = {
  state: 'checked', hop: null, reason: null, problems: [],
  facts: {
    os: 'Linux', machine: 'x86_64', kernel: '6.12.48', supportsCpuIdentity: false, kvm: 'usable', freeGib: 120,
    systemdUser: true, gocryptfs: true, swap: false, part: null,
  },
}

function refused(refusal: 'keyRefused' | 'keysOnly'): ServerHealth {
  return { state: 'unreachable', hop: 'server', refusal, reason: null, facts: null, problems: [] }
}

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: 'new-1', name: 'box', host: '203.0.113.5', port: 2222, user: 'root', isRoot: true, profiles: [],
    ownKey: null, publicKey: 'ssh-ed25519 AAAAappkey', route: { kind: 'system', hasPassword: false },
    autoStart: true, health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
    usable: false, installable: true, hostKey: `ssh-ed25519 ${FINGERPRINT}`, ...overrides,
  }
}

/** The person's side of the dialog: nothing is sent before «This is my server». */
function stubKeys(confirmed: string[]) {
  api.ownKeys = async () => []
  api.ownKeyInfos = async () => [
    { name: 'id_ed25519', kind: 'ssh-ed25519', fingerprint: 'SHA256:own', comment: 'me@laptop', passphrase: false },
  ]
  api.confirmServerHostKey = async (id, fingerprint) => {
    confirmed.push(fingerprint)
    return makeServer({ id, hostKeyConfirmed: true })
  }
}

async function confirmServer() {
  await waitFor(() => assert.ok(screen.getByText(FINGERPRINT)))
  await userClick(screen.getByRole('button', { name: 'This is my server' }))
  await waitFor(() => assert.ok(screen.getByText('Confirmed: this is your server')))
}

async function addServer() {
  api.listServers = async () => []
  renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
  fireEvent.change(screen.getByPlaceholderText('box.example.net'), { target: { value: '203.0.113.5' } })
  fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'root' } })
  await userClick(screen.getByRole('button', { name: 'Add' }))
}

describe('a server that does not accept the app’s key yet', () => {
  it('shows the host key first, then logs in once with the password and closes', async () => {
    const confirmed: string[] = []
    stubKeys(confirmed)
    api.addServer = async () => makeServer()
    const checked: string[] = []
    api.checkServer = async id => { checked.push(id); return makeServer({ health: refused('keyRefused') }) }
    const sent: unknown[] = []
    api.addServerKey = async (id, way) => {
      sent.push([id, way])
      return makeServer({ health: CHECKED, usable: true })
    }

    await addServer()
    await waitFor(() => assert.ok(screen.getByText('Add the app’s key to the server')))
    assert.deepEqual(checked, ['new-1'], 'a new key is checked right away, nothing to paste')
    assert.ok(screen.getByText('ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub'))
    assert.equal(screen.queryByText(/Permission denied/), null)
    const field = screen.getByLabelText(PASSWORD_FIELD, { selector: 'input' }) as HTMLInputElement
    assert.equal(field.disabled, true, 'nothing is typed before the server is confirmed')

    await confirmServer()
    assert.deepEqual(confirmed, [FINGERPRINT])
    fireEvent.change(field, { target: { value: 'correct horse' } })
    await userClick(screen.getByRole('button', { name: 'Add key' }))

    await waitFor(() => assert.equal(screen.queryByText('Add the app’s key to the server'), null))
    assert.deepEqual(sent, [['new-1', { password: 'correct horse' }]])
    assert.ok(screen.getByText('Install the app’s part on the server to run profiles here'), 'checked: the next step')
  })

  it('shows one progress line in place of the field while it works', async () => {
    stubKeys([])
    api.addServer = async () => makeServer()
    api.checkServer = async () => makeServer({ health: refused('keyRefused') })
    let finish: (s: ServerView) => void = () => {}
    api.addServerKey = () => new Promise(done => { finish = done })

    await addServer()
    await confirmServer()
    fireEvent.change(screen.getByLabelText(PASSWORD_FIELD, { selector: 'input' }), { target: { value: 'pw' } })
    await userClick(screen.getByRole('button', { name: 'Add key' }))
    await waitFor(() => assert.ok(screen.getByText('Logging in to 203.0.113.5 and adding the key…')))
    assert.equal(document.querySelector('input[aria-label^="Password of root"]'), null, 'no field to type in')
    await act(async () => { finish(makeServer({ health: CHECKED, usable: true })) })
    await waitFor(() => assert.equal(screen.queryByText('Add the app’s key to the server'), null))
  })

  it('says a wrong password in plain words and keeps no copy of it', async () => {
    stubKeys([])
    api.addServer = async () => makeServer()
    api.checkServer = async () => makeServer({ health: refused('keyRefused'), hostKeyConfirmed: true })
    api.addServerKey = async () => {
      throw new CoreError({ kind: 'invalid', code: 'serverKeySetup', params: { name: 'box', why: 'wrongPassword' } })
    }

    await addServer()
    const field = await screen.findByLabelText(PASSWORD_FIELD, { selector: 'input' }) as HTMLInputElement
    assert.ok(screen.getByText('Confirmed: this is your server'), 'confirmed before: not asked again')
    fireEvent.change(field, { target: { value: 'wrong' } })
    await userClick(screen.getByRole('button', { name: 'Add key' }))

    await waitFor(() => assert.ok(screen.getByText('The server did not accept this password.')))
    assert.equal((screen.getByLabelText(PASSWORD_FIELD, { selector: 'input' }) as HTMLInputElement).value, '')
    assert.ok(screen.getByText('Add the app’s key to the server'), 'still open for another try')
  })

  it('offers only the person’s key on a server that takes keys only', async () => {
    stubKeys([])
    api.addServer = async () => makeServer()
    api.checkServer = async () => makeServer({ health: refused('keysOnly'), hostKeyConfirmed: true })
    const sent: unknown[] = []
    api.addServerKey = async (id, way) => { sent.push(way); return makeServer({ health: CHECKED, usable: true }) }

    await addServer()
    await waitFor(() => assert.ok(screen.getByText('Add the app’s key to the server')))
    assert.equal(screen.queryByRole('radio', { name: 'Password' }), null)
    assert.equal(screen.queryByLabelText(PASSWORD_FIELD, { selector: 'input' }), null)
    await waitFor(() => assert.ok(screen.getByText('Only this key is offered; your SSH agent is not used.')))
    await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Add key' }) as HTMLButtonElement).disabled, false))
    await userClick(screen.getByRole('button', { name: 'Add key' }))
    await waitFor(() => assert.deepEqual(sent, [{ key: 'id_ed25519' }]))
  })

  it('asks from the server row’s «Check» too', async () => {
    const server = makeServer({ health: refused('keyRefused'), hostKeyConfirmed: true })
    stubKeys([])
    api.listServers = async () => [server]
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.checkServer = async () => server
    api.addServerKey = async () => makeServer({ health: CHECKED, usable: true })

    renderUi(h(ServerSettings))
    await screen.findByRole('button', { name: 'box' })
    await userClick(screen.getByRole('button', { name: 'Check' }))
    const field = await screen.findByLabelText(PASSWORD_FIELD, { selector: 'input' })
    fireEvent.change(field, { target: { value: 'pw' } })
    await userClick(screen.getByRole('button', { name: 'Add key' }))
    await waitFor(() => assert.equal(screen.queryByText('Add the app’s key to the server'), null))
  })

  it('words every key setup error without ssh’s own words', () => {
    for (const [why, words] of [
      ['noPasswords', '“box” does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.'],
      ['hostKeyChanged', '“box” shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.'],
      ['noAnswer', 'Nothing answers at the address of “box”. Check the host and the port.'],
      ['route', 'Could not reach “box” through its proxy or tunnel.'],
      ['stillRefused', 'The key was added, but “box” still does not accept it. Its SSH settings may read keys from another place.'],
      ['passwordLine', 'Enter the password on one line.'],
      ['hostKeyUnconfirmed', 'Confirm that this is your server first: nothing was sent to it.'],
      ['keyRefused', '“box” did not accept this key.'],
    ] as const) {
      const err = new CoreError({ kind: 'invalid', code: 'serverKeySetup', params: { name: 'box', why } })
      assert.equal(errorMessage(err), words)
    }
  })
})
