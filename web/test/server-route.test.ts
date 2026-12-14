/* ADR 0019 Phase 3b UI tests: WireGuard server route option, HealthLine
   fallback, RouteRows picker & switch-back, and AddServerDialog submit gating. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { api, CoreError, errorMessage, type NewServer, type RouteInput, type ServerView } from '../src/shared/api.ts'
import { AddServerDialog } from '../src/features/settings/components/AddServerDialog.tsx'
import { HealthLine } from '../src/features/settings/components/HealthLine.tsx'
import { RouteRows } from '../src/features/settings/components/RouteRows.tsx'
import { ROUTE_KINDS, routeHint } from '../src/features/settings/components/route-words.ts'

const origOwnKeys = api.ownKeys
const origAddServer = api.addServer
const origPickServerWireguard = api.pickServerWireguard
const origChooseServerWireguard = api.chooseServerWireguard
const origSetServerRoute = api.setServerRoute

afterEach(() => {
  api.ownKeys = origOwnKeys
  api.addServer = origAddServer
  api.pickServerWireguard = origPickServerWireguard
  api.chooseServerWireguard = origChooseServerWireguard
  api.setServerRoute = origSetServerRoute
})

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByRole('option', { name: optionName })
  await userPress(item)
}

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: '0123456789abcdef',
    name: 'hetzner-1',
    host: '203.0.113.10',
    port: 22,
    user: 'anclav',
    isRoot: false,
    profiles: [],
    ownKey: 'id_ed25519',
    publicKey: null,
    route: { kind: 'system', hasPassword: false },
    autoStart: true,
    health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
    usable: false,
    installable: false,
    ...overrides,
  }
}

describe('ADR 0019 Phase 3b: WireGuard server route UI', () => {
  it('exposes wireguard in ROUTE_KINDS and provides accurate routeHint text', () => {
    const wg = ROUTE_KINDS.find(o => o.value === 'wireguard')
    assert.ok(wg)
    assert.equal(wg.label, 'Through a WireGuard tunnel')
    const hint = routeHint('wireguard')
    assert.ok(hint.includes('WireGuard'))
    assert.ok(hint.includes('this computer'))
    assert.ok(!hint.includes('Mac'))
  })

  it('uses WireGuard fallback wording in HealthLine when route hop fails', () => {
    const withEndpoint = makeServer({
      route: { kind: 'wireguard', endpoint: 'vpn.example.net:51820', address: '10.66.0.2/32', hasPassword: false },
      health: { state: 'unreachable', hop: 'route', reason: 'handshake timeout', facts: null, problems: [] },
    })
    const first = renderUi(h(HealthLine, { server: withEndpoint }))
    assert.ok(screen.getByText('No connection through vpn.example.net:51820'))
    first.unmount()

    const withoutEndpoint = makeServer({
      route: { kind: 'wireguard', hasPassword: false },
      health: { state: 'unreachable', hop: 'route', reason: null, facts: null, problems: [] },
    })
    const second = renderUi(h(HealthLine, { server: withoutEndpoint }))
    assert.ok(screen.getByText('No connection through the WireGuard tunnel'))
    second.unmount()

    const proxyFallback = makeServer({
      route: { kind: 'socks5', hasPassword: false },
      health: { state: 'unreachable', hop: 'route', reason: null, facts: null, problems: [] },
    })
    renderUi(h(HealthLine, { server: proxyFallback }))
    assert.ok(screen.getByText('No connection through the proxy'))
  })

  it('renders existing WireGuard route in RouteRows, replaces .conf, and switches back to Direct', async () => {
    const wgServer = makeServer({
      route: { kind: 'wireguard', endpoint: 'vpn1.example.net:51820', address: '10.66.0.2/32', hasPassword: false },
    })
    const chosen: string[] = []
    const routeCalls: Array<{ id: string; route: RouteInput }> = []
    let latest: ServerView = wgServer

    api.chooseServerWireguard = async id => {
      chosen.push(id)
      return makeServer({
        id,
        route: { kind: 'wireguard', endpoint: 'vpn2.example.net:51820', address: '10.66.0.9/32', hasPassword: false },
      })
    }
    api.setServerRoute = async (id, route) => {
      routeCalls.push({ id, route })
      return makeServer({ id, route: { kind: 'system', hasPassword: false } })
    }

    const view = renderUi(h(RouteRows, { server: wgServer, onChange: s => { latest = s }, icon: null }))
    assert.ok(screen.getByText('vpn1.example.net:51820'))
    assert.ok(screen.getByText('10.66.0.2/32'))

    await userClick(screen.getByRole('button', { name: 'Replace…' }))
    await waitFor(() => assert.deepEqual(chosen, ['0123456789abcdef']))
    assert.equal(latest.route.endpoint, 'vpn2.example.net:51820')

    view.rerender(h(RouteRows, { server: latest, onChange: s => { latest = s }, icon: null }))
    assert.ok(screen.getByText('vpn2.example.net:51820'))

    await pickOption('Connection', 'Directly')
    await waitFor(() => assert.deepEqual(routeCalls, [{ id: '0123456789abcdef', route: { kind: 'system' } }]))
  })

  it('gates AddServerDialog submit until a WireGuard .conf is picked and sends only the token', async () => {
    api.ownKeys = async () => ['id_ed25519']
    let pickCount = 0
    api.pickServerWireguard = async () => {
      pickCount += 1
      return { token: `tok-${pickCount}`, endpoint: `wg${pickCount}.example.net:51820`, address: '10.77.0.2/32' }
    }
    const addedPayloads: NewServer[] = []
    api.addServer = async payload => {
      addedPayloads.push(payload)
      return makeServer({
        host: payload.host,
        user: payload.user,
        route: { kind: 'wireguard', endpoint: 'wg2.example.net:51820', address: '10.77.0.2/32', hasPassword: false },
      })
    }

    renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
    await waitFor(() => assert.ok(screen.getByPlaceholderText('box.example.net')))

    await act(async () => {
      fireEvent.change(screen.getByPlaceholderText('box.example.net'), { target: { value: '203.0.113.42' } })
      fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'anclav' } })
    })

    const addBtn = () => screen.getByRole('button', { name: 'Add' }) as HTMLButtonElement
    assert.equal(addBtn().disabled, false)

    await pickOption('Connection', 'Through a WireGuard tunnel')
    assert.equal(addBtn().disabled, true)

    await userClick(screen.getByRole('button', { name: 'Choose .conf…' }))
    await waitFor(() => assert.ok(screen.getByText('wg1.example.net:51820')))
    assert.ok(screen.getByText('10.77.0.2/32'))
    assert.equal(addBtn().disabled, false)

    await userClick(screen.getByRole('button', { name: 'Clear' }))
    assert.equal(addBtn().disabled, true)

    await userClick(screen.getByRole('button', { name: 'Choose .conf…' }))
    await waitFor(() => assert.ok(screen.getByText('wg2.example.net:51820')))
    assert.equal(addBtn().disabled, false)

    await userClick(addBtn())
    await waitFor(() => assert.equal(addedPayloads.length, 1))
    assert.deepEqual(addedPayloads[0].route, { kind: 'wireguard', token: 'tok-2' })
  })

  it('disables Connection select while busy and reverts Directly selection on setServerRoute failure', async () => {
    const wgServer = makeServer({
      route: { kind: 'wireguard', endpoint: 'vpn1.example.net:51820', address: '10.66.0.2/32', hasPassword: false },
    })
    let rejectRoute: ((e: Error) => void) | null = null
    api.setServerRoute = () => new Promise<ServerView>((_, reject) => { rejectRoute = reject })

    renderUi(h(RouteRows, { server: wgServer, onChange: () => {}, icon: null }))
    await pickOption('Connection', 'Directly')

    const combo = screen.getByRole('combobox', { name: 'Connection' }) as HTMLButtonElement
    assert.equal(combo.disabled, true)

    await act(async () => {
      rejectRoute?.(new Error('save failed'))
    })
    await waitFor(() => assert.equal(combo.disabled, false))
    assert.ok(screen.getByText('vpn1.example.net:51820'))
  })

  it('ignores stale WireGuard picker results after dialog close/reopen and disables WG buttons during add', async () => {
    api.ownKeys = async () => ['id_ed25519']
    let resolvePick: ((v: { token: string; endpoint: string; address: string }) => void) | null = null
    api.pickServerWireguard = () => new Promise(resolve => { resolvePick = resolve })
    let resolveAdd: ((v: ServerView) => void) | null = null
    api.addServer = () => new Promise(resolve => { resolveAdd = resolve })

    const view = renderUi(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
    await waitFor(() => assert.ok(screen.getByPlaceholderText('box.example.net')))

    await pickOption('Connection', 'Through a WireGuard tunnel')
    await userClick(screen.getByRole('button', { name: 'Choose .conf…' }))

    // Close and reopen while the first pick is still in flight; stale result must be ignored.
    view.rerender(h(AddServerDialog, { open: false, onOpenChange: () => {}, onAdded: () => {} }))
    view.rerender(h(AddServerDialog, { open: true, onOpenChange: () => {}, onAdded: () => {} }))
    await act(async () => {
      resolvePick?.({ token: 'stale-tok', endpoint: 'stale.example.net:51820', address: '10.0.0.1/32' })
    })
    assert.equal(screen.queryByText('stale.example.net:51820'), null)

    // Pick fresh config, fill fields, start Add, and verify Replace/Clear are disabled while adding.
    api.pickServerWireguard = async () => ({
      token: 'fresh-tok', endpoint: 'fresh.example.net:51820', address: '10.88.0.2/32',
    })
    await act(async () => {
      fireEvent.change(screen.getByPlaceholderText('box.example.net'), { target: { value: '203.0.113.99' } })
      fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'anclav' } })
    })
    await pickOption('Connection', 'Through a WireGuard tunnel')
    await userClick(screen.getByRole('button', { name: 'Choose .conf…' }))
    await waitFor(() => assert.ok(screen.getByText('fresh.example.net:51820')))

    await userClick(screen.getByRole('button', { name: 'Add' }))
    assert.equal((screen.getByRole('button', { name: 'Replace…' }) as HTMLButtonElement).disabled, true)
    assert.equal((screen.getByRole('button', { name: 'Clear' }) as HTMLButtonElement).disabled, true)

    await act(async () => {
      resolveAdd?.(makeServer({ host: '203.0.113.99' }))
    })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Check' })))
  })

  it('formats wireguardMissing serverValue errors cleanly', () => {
    const err = new CoreError({
      kind: 'invalid',
      code: 'serverValue',
      params: { why: 'wireguardMissing' },
    })
    assert.equal(errorMessage(err), 'Choose the WireGuard configuration file again.')
  })
})
