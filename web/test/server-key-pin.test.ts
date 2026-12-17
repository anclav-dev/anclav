/* The key dialog against what changes under it (W6-06, W6-08): a pinned host
   key that changed while the dialog was open brings the comparison back
   instead of «Confirmed», the pin is read again before anything is sent, and
   a key pair with a passphrase is listed but cannot be picked. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, errorMessage, type ServerView } from '../src/shared/api.ts'
import { ServerKeyDialog } from '../src/features/settings/components/ServerKeyDialog.tsx'

const orig = {
  ownKeyInfos: api.ownKeyInfos,
  confirmServerHostKey: api.confirmServerHostKey,
  addServerKey: api.addServerKey,
  listServers: api.listServers,
}
afterEach(() => { Object.assign(api, orig) })

const FIRST = 'SHA256:q1Lr8XyZ0bN4cV7mK2pT9sW3dF6gH5jA8eU1iO0yRtE'
const OTHER = 'SHA256:Zz9Yy8Xx7Ww6Vv5Uu4Tt3Ss2Rr1Qq0Pp9Oo8Nn7Mm6Ll5'

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: 'box-1', name: 'box', host: '203.0.113.5', port: 22, user: 'root', isRoot: true, profiles: [],
    ownKey: null, publicKey: 'ssh-ed25519 AAAAappkey', route: { kind: 'system', hasPassword: false },
    autoStart: true,
    health: { state: 'unreachable', hop: 'server', refusal: 'keyRefused', reason: null, facts: null, problems: [] },
    usable: false, installable: false, hostKey: `ssh-ed25519 ${FIRST}`, ...overrides,
  }
}

function dialog(server: ServerView, onChange: (s: ServerView) => void = () => {}) {
  return h(ServerKeyDialog, { server, onOpenChange: () => {}, onAdded: () => {}, onChange })
}

describe('the key dialog and a pin that changes', () => {
  it('drops «Confirmed» when the same server shows another host key', async () => {
    let listed = makeServer()
    api.listServers = async () => [listed]
    api.ownKeyInfos = async () => []
    api.confirmServerHostKey = async () => makeServer({ hostKeyConfirmed: true })
    const seen: ServerView[] = []
    const ui = renderUi(dialog(listed, s => seen.push(s)))
    await userClick(await screen.findByRole('button', { name: 'This is my server' }))
    await waitFor(() => assert.ok(screen.getByText('Confirmed: this is your server')))
    assert.ok(seen.some(s => s.hostKeyConfirmed), 'the confirmed view goes up to the page')

    listed = makeServer({ hostKey: `ssh-ed25519 ${OTHER}`, hostKeyConfirmed: false })
    ui.rerender(dialog(listed))
    await waitFor(() => assert.ok(screen.getByText(OTHER)))
    assert.equal(screen.queryByText('Confirmed: this is your server'), null)
    assert.ok(screen.getByRole('button', { name: 'This is my server' }), 'the comparison is back')
  })

  it('reads the pin again before sending and stops when it changed', async () => {
    let listed = makeServer({ hostKeyConfirmed: true })
    api.listServers = async () => [listed]
    api.ownKeyInfos = async () => []
    const sent: unknown[] = []
    api.addServerKey = async (_id, way) => { sent.push(way); return makeServer() }
    renderUi(dialog(listed))
    const field = await screen.findByLabelText(/^Password of root/, { selector: 'input' })
    listed = makeServer({ hostKey: `ssh-ed25519 ${OTHER}` })
    fireEvent.change(field, { target: { value: 'pw' } })
    await userClick(screen.getByRole('button', { name: 'Add key' }))
    await waitFor(() => assert.ok(screen.getByText('The server’s identity changed: compare it again.')))
    assert.deepEqual(sent, [], 'nothing went to the server')
    assert.ok(screen.getByRole('button', { name: 'This is my server' }))
  })

  it('lists a key pair with a passphrase as not usable and picks another', async () => {
    api.listServers = async () => [makeServer({ hostKeyConfirmed: true })]
    api.ownKeyInfos = async () => [
      { name: 'locked', kind: 'ssh-ed25519', fingerprint: 'SHA256:a', comment: 'me', passphrase: true },
      { name: 'plain', kind: 'ssh-ed25519', fingerprint: 'SHA256:b', comment: 'me', passphrase: false },
    ]
    const sent: unknown[] = []
    api.addServerKey = async (_id, way) => { sent.push(way); return makeServer() }
    renderUi(dialog(makeServer({ hostKeyConfirmed: true })))
    await userClick(await screen.findByRole('button', { name: 'My SSH key' }))
    await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Add key' }) as HTMLButtonElement).disabled, false))
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Add key' })) })
    await waitFor(() => assert.deepEqual(sent, [{ key: 'plain' }]))
    const err = new CoreError({ kind: 'invalid', code: 'serverKeySetup', params: { name: 'box', why: 'keyHasPassphrase' } })
    assert.equal(errorMessage(err), 'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.')
  })
})
