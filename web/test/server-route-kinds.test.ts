/* A server's «Connection» (ADR 0019): Directly / Through Tor / Through a proxy
   (picked from the proxy list, «Add new…» at its end) / Through a WireGuard
   tunnel / Through another server (SSH). Only the chosen way's fields show;
   old typed-in proxies still show and load. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { api, type RouteInput, type SavedProxyView, type ServerView } from '../src/shared/api.ts'
import { AddServerDialog } from '../src/features/settings/components/AddServerDialog.tsx'
import { RouteRows } from '../src/features/settings/components/RouteRows.tsx'
import { ROUTE_KINDS, routeKindOf } from '../src/features/settings/components/route-words.ts'

const orig = {
  setServerRoute: api.setServerRoute,
  listProxies: api.listProxies,
  listServers: api.listServers,
  parseProxyLine: api.parseProxyLine,
  saveProxy: api.saveProxy,
  ownKeys: api.ownKeys,
  addServer: api.addServer,
  checkServer: api.checkServer,
}
afterEach(() => { Object.assign(api, orig) })

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: '0123456789abcdef', name: 'far', host: '203.0.113.10', port: 22, user: 'anclav', isRoot: false, profiles: [],
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
    usable: false, installable: false, ...overrides,
  }
}

const HOME: SavedProxyView = {
  id: 'p-home', name: 'home', kind: 'socks5', endpoint: '198.51.100.4:1080', user: 'me', hasPassword: true,
  names: 'proxy', profileCount: 0, profiles: [],
}

function stubRoute() {
  const sent: RouteInput[] = []
  api.setServerRoute = async (id, route) => { sent.push(route); return makeServer({ id }) }
  return sent
}

describe('a server’s connection', () => {
  it('offers the five ways, Tor and SSH on their own, no SOCKS5-or-Tor mix', () => {
    assert.deepEqual(ROUTE_KINDS.map(o => o.label), [
      'Directly', 'Through Tor', 'Through a proxy', 'Through a WireGuard tunnel', 'Through another server (SSH)',
    ])
    assert.equal(routeKindOf(makeServer({ via: 'aa', route: { kind: 'none', hasPassword: false } })), 'server')
    assert.equal(routeKindOf(makeServer({ route: { kind: 'http', endpoint: 'p:1', hasPassword: false } })), 'proxy')
    assert.equal(routeKindOf(makeServer({ route: { kind: 'tor', hasPassword: false } })), 'tor')
  })

  it('goes through Tor with one pick', async () => {
    const sent = stubRoute()
    renderUi(h(RouteRows, { server: makeServer(), onChange: () => {}, icon: null }))
    await pickOption('Connection', 'Through Tor')
    await waitFor(() => assert.deepEqual(sent, [{ kind: 'tor' }]))
    assert.equal(screen.queryByRole('combobox', { name: 'Proxy' }), null, 'nothing to fill in')
  })

  it('takes a proxy from the list, or a new one added to it', async () => {
    const sent = stubRoute()
    api.listProxies = async () => [HOME]
    api.parseProxyLine = async () => ({ kind: 'http', endpoint: '192.0.2.7:3128', user: 'u', password: 'pw' })
    const saved: unknown[] = []
    api.saveProxy = async input => { saved.push(input); return { ...HOME, id: 'p-new', name: undefined, kind: 'http', endpoint: '192.0.2.7:3128' } }
    renderUi(h(RouteRows, { server: makeServer(), onChange: () => {}, icon: null }))
    await pickOption('Connection', 'Through a proxy')
    assert.equal(screen.queryByPlaceholderText('host:port'), null, 'no empty fields')
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await pickOption('Proxy', 'home SOCKS5 · 198.51.100.4:1080')
    await waitFor(() => assert.deepEqual(sent, [{ kind: 'saved', proxyId: 'p-home' }]))

    await pickOption('Proxy', 'Add new…')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'http://u:pw@192.0.2.7:3128' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.deepEqual(sent.at(-1), { kind: 'saved', proxyId: 'p-new' }))
    assert.equal(saved.length, 1)
  })

  it('still shows a proxy typed in before', async () => {
    api.listProxies = async () => [HOME]
    const typed = makeServer({ route: { kind: 'socks5', endpoint: '203.0.113.99:1080', hasPassword: false } })
    renderUi(h(RouteRows, { server: typed, onChange: () => {}, icon: null }))
    await waitFor(() => assert.ok(screen.getByRole('combobox', { name: 'Proxy' }).textContent?.includes('203.0.113.99:1080')))
  })

  it('goes through another kept server reached without a further one', async () => {
    const sent = stubRoute()
    const self = makeServer()
    api.listServers = async () => [
      self,
      makeServer({ id: 'near000000000001', name: 'near', host: '198.51.100.20' }),
      makeServer({ id: 'chain00000000002', name: 'chained', via: 'near000000000001' }),
    ]
    renderUi(h(RouteRows, { server: self, onChange: () => {}, icon: null }))
    await pickOption('Connection', 'Through another server (SSH)')
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Through server' }) as HTMLButtonElement).disabled, false))
    const trigger = screen.getByRole('combobox', { name: 'Through server' })
    await act(async () => {
      fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
      fireEvent.mouseDown(trigger, { button: 0 })
      fireEvent.click(trigger)
    })
    const near = await screen.findByRole('option', { name: 'near anclav@198.51.100.20' })
    assert.equal(screen.queryByRole('option', { name: /chained/ }), null, 'one step only')
    assert.equal(screen.queryByRole('option', { name: /^far/ }), null, 'not itself')
    await userPress(near)
    await waitFor(() => assert.deepEqual(sent, [{ kind: 'server', serverId: 'near000000000001' }]))
  })

  it('adds a server behind a proxy of the list', async () => {
    api.ownKeys = async () => ['id_ed25519']
    api.listProxies = async () => [HOME]
    const added: RouteInput[] = []
    api.addServer = async payload => { added.push(payload.route); return makeServer() }
    api.checkServer = async () => makeServer()
    renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
    fireEvent.change(await screen.findByPlaceholderText('box.example.net'), { target: { value: '203.0.113.42' } })
    fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'anclav' } })
    await pickOption('Connection', 'Through a proxy')
    const addBtn = () => screen.getByRole('button', { name: 'Add' }) as HTMLButtonElement
    assert.equal(addBtn().disabled, true, 'a proxy is picked first')
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await pickOption('Proxy', 'home SOCKS5 · 198.51.100.4:1080')
    await userClick(addBtn())
    await waitFor(() => assert.deepEqual(added, [{ kind: 'saved', proxyId: 'p-home' }]))
  })
})
