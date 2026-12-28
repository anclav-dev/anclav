/* 1-click Local VPN / Proxy discovery (ADR 0039) & VPN client URI hints:
   - VPN share URIs (`vless://`, `vmess://`, `trojan://`, `hysteria2://`, `hy2://`,
     `ss://`, `tuic://`, `vpn://`) throw a direct "Detect local VPN" hint without
     calling `parseProxyLine` or leaking URI secrets.
   - `LocalVpnDetect` connects unauthenticated local proxies in 1 click, reuses
     matching saved proxies without duplicating, and opens pre-filled credential
     entry for auth-required ports.
   - `ExitSection` exposes local VPN detection for local profiles only (never
     for remote server profiles).
   - `ProxyLibrarySection` exposes local VPN detection to save straight into the
     shared proxy library. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { ProxyLibrarySection } from '../src/features/settings/components/ProxyLibrarySection.tsx'
import {
  api, type DetectedLocalProxyView, type ProfileDetail, type SaveProxyInput, type SavedProxyView,
} from '../src/shared/api.ts'
import { LocalVpnDetect } from '../src/shared/local-vpn-detect.tsx'
import { ProxyPicker } from '../src/shared/proxy-pick.tsx'
import { resolveProxyLine, vpnClientUriScheme } from '../src/shared/proxy-protocol.ts'

const originalApi = {
  parseProxyLine: api.parseProxyLine,
  probeProxyProtocol: api.probeProxyProtocol,
  detectLocalProxies: api.detectLocalProxies,
  saveProxy: api.saveProxy,
  listProxies: api.listProxies,
  onProxyCheck: api.onProxyCheck,
  checkProxies: api.checkProxies,
  bindSavedProxy: api.bindSavedProxy,
}

afterEach(() => { Object.assign(api, originalApi) })

function makeSaved(input: SaveProxyInput, id = 'px-local'): SavedProxyView {
  return {
    id,
    name: input.name,
    kind: input.kind,
    endpoint: input.endpoint,
    user: input.user,
    hasPassword: Boolean(input.password),
    names: input.names ?? 'proxy',
    profileCount: 0,
    profiles: [],
  }
}

function profileWith(location: 'local' | 'server', exitView: ProfileDetail['exitView']): ProfileDetail {
  return {
    id: `prof-${location}`,
    name: 'Test',
    state: 'stopped',
    location,
    exit: exitView.kind,
    exitView,
    exitPin: { mode: 'off' },
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 },
    stale: false,
    outdated: false,
    exitChanged: false,
    components: [],
    browserCap: 'ready',
    projects: 0,
    encrypted: false,
  } as unknown as ProfileDetail
}

describe('VPN client URI diagnostics in proxy-protocol', () => {
  it('detects all supported VPN share URI schemes and ignores HTTP/SOCKS5', () => {
    for (const [uri, scheme] of [
      ['vless://secret-uuid@example.com:443?security=reality#Node', 'vless'],
      ['VMESS://eyJhZGQiOiIxLjIuMy40In0=', 'vmess'],
      ['trojan://secret-pass@example.com:443', 'trojan'],
      ['hysteria2://secret@example.com:443', 'hysteria2'],
      ['hy2://secret@example.com:443', 'hy2'],
      ['ss://YWVzLTI1Ni1nY206c2VjcmV0@1.2.3.4:8388', 'ss'],
      ['tuic://uuid:pass@example.com:443', 'tuic'],
      ['vpn://AAAA-amnezia-payload', 'vpn'],
    ] as const) {
      assert.equal(vpnClientUriScheme(uri), scheme)
    }
    assert.equal(vpnClientUriScheme('socks5://127.0.0.1:7890'), null)
    assert.equal(vpnClientUriScheme('http://127.0.0.1:7890'), null)
    assert.equal(vpnClientUriScheme('127.0.0.1:10808'), null)
  })

  it('rejects vless:// and hysteria2:// with Detect local VPN hint without calling parseProxyLine or leaking secrets', async () => {
    let parseCalls = 0
    api.parseProxyLine = async () => {
      parseCalls++
      throw new Error('must not be called')
    }

    const secretUuid = 'deadbeef-1111-2222-3333-secretuuid99'
    await assert.rejects(
      resolveProxyLine(`vless://${secretUuid}@vpn.example:443?security=reality`, 'auto'),
      (err: unknown) => err instanceof Error
        && err.message.includes('vless://')
        && err.message.includes('Detect local VPN')
        && !err.message.includes(secretUuid),
    )

    const hySecret = 'super-secret-hy2-token'
    await assert.rejects(
      resolveProxyLine(`hysteria2://${hySecret}@vpn.example:443`, 'socks5'),
      (err: unknown) => err instanceof Error
        && err.message.includes('hysteria2://')
        && err.message.includes('Detect local VPN')
        && !err.message.includes(hySecret),
    )

    assert.equal(parseCalls, 0)
  })
})

describe('LocalVpnDetect UI and integrations', () => {
  it('saves and connects an unauthenticated detected proxy in 1 click and reuses an already saved one', async () => {
    const existing: SavedProxyView = {
      id: 'px-clash',
      name: 'Clash / Mihomo',
      kind: 'socks5',
      endpoint: '127.0.0.1:7890',
      hasPassword: false,
      names: 'proxy',
      profileCount: 0,
      profiles: [],
    }
    const detected: DetectedLocalProxyView[] = [
      { kind: 'socks5', endpoint: '127.0.0.1:7890', port: 7890, appHint: 'Clash / Mihomo', requiresAuth: false, rttMs: 1, savedProxyId: 'px-clash' },
      { kind: 'http', endpoint: '127.0.0.1:10809', port: 10809, appHint: 'v2rayN / Nekoray', requiresAuth: false, rttMs: 2 },
    ]
    const savedCalls: SaveProxyInput[] = []
    const picked: SavedProxyView[] = []
    api.detectLocalProxies = async () => detected
    api.saveProxy = async input => {
      savedCalls.push(input)
      return makeSaved(input, 'px-v2ray')
    }

    renderUi(h(LocalVpnDetect, { savedProxies: [existing], onPick: p => picked.push(p) }))
    await userClick(screen.getByRole('button', { name: 'Detect local VPN' }))

    assert.ok(await screen.findByText('Clash / Mihomo · 127.0.0.1:7890 · SOCKS5'))
    assert.ok(screen.getByText('v2rayN / Nekoray · 127.0.0.1:10809 · HTTP'))

    const buttons = screen.getAllByRole('button', { name: 'Connect' })
    await userClick(buttons[0])
    assert.equal(savedCalls.length, 0, 'existing saved proxy must be reused without duplicating')
    assert.equal(picked[0]?.id, 'px-clash')

    await userClick(buttons[1])
    await waitFor(() => assert.equal(picked.length, 2))
    assert.equal(savedCalls.length, 1)
    assert.deepEqual(savedCalls[0], {
      name: 'v2rayN / Nekoray',
      kind: 'http',
      endpoint: '127.0.0.1:10809',
      names: 'proxy',
    })
    assert.equal(picked[1]?.id, 'px-v2ray')
  })

  it('shows Auth required badge and pre-fills ProxyPicker NewProxyLine instead of saving without credentials', async () => {
    let saveCalls = 0
    api.detectLocalProxies = async () => [{
      kind: 'socks5', endpoint: '127.0.0.1:12334', port: 12334, appHint: 'Hiddify', requiresAuth: true, rttMs: 2,
    }]
    api.saveProxy = async input => { saveCalls++; return makeSaved(input) }

    renderUi(h(ProxyPicker, {
      proxies: [{ id: 'p-1', kind: 'http', endpoint: '198.51.100.1:8080', hasPassword: false, names: 'proxy', profileCount: 0, profiles: [] }],
      value: 'p-1',
      onPick: () => {},
    }))

    await userClick(screen.getByRole('button', { name: 'Detect local VPN' }))
    assert.ok(await screen.findByText('Auth required'))
    await userClick(screen.getByRole('button', { name: 'Enter credentials' }))

    const input = await screen.findByLabelText('Paste a proxy line') as HTMLInputElement
    assert.equal(input.value, 'socks5://127.0.0.1:12334')
    assert.equal(saveCalls, 0, 'auth-required proxy must not be saved without credentials')
  })

  it('shows helpful empty-state message when no local proxy is found', async () => {
    api.detectLocalProxies = async () => []
    renderUi(h(LocalVpnDetect, { onPick: () => {} }))
    await userClick(screen.getByRole('button', { name: 'Detect local VPN' }))
    assert.ok(await screen.findByText(/No local VPN proxy found on 127\.0\.0\.1\./))
  })

  it('shows Detect local VPN in ExitSection for local profiles and hides it for remote server profiles', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}

    const localView = renderUi(h(ExitSection, {
      profile: profileWith('local', { kind: 'socks5', endpoint: '198.51.100.1:1080', hasPassword: false }),
      onChange: () => {},
    }))
    assert.ok(await screen.findByRole('button', { name: 'Detect local VPN' }))
    localView.unmount()

    renderUi(h(ExitSection, {
      profile: profileWith('server', { kind: 'socks5', endpoint: '198.51.100.1:1080', hasPassword: false }),
      onChange: () => {},
    }))
    await waitFor(() => assert.ok(screen.getByRole('combobox', { name: 'Proxy' })))
    assert.equal(screen.queryByRole('button', { name: 'Detect local VPN' }), null)
  })

  it('discovers and saves a local VPN proxy directly from ProxyLibrarySection', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.detectLocalProxies = async () => [{
      kind: 'socks5', endpoint: '127.0.0.1:10808', port: 10808, appHint: 'v2rayN / Nekoray', requiresAuth: false, rttMs: 1,
    }]
    api.saveProxy = async input => makeSaved(input, 'px-v2ray-lib')

    renderUi(h(ProxyLibrarySection))
    await userClick(await screen.findByRole('button', { name: 'Detect local VPN' }))
    assert.ok(await screen.findByText('v2rayN / Nekoray · 127.0.0.1:10808 · SOCKS5'))
    await userClick(screen.getByRole('button', { name: 'Add' }))

    assert.ok(await screen.findByText('Saved'))
    assert.ok(screen.getByText('v2rayN / Nekoray'))
  })
})
